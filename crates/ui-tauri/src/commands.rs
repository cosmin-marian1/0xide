use std::path::PathBuf;

use ai_mixer::{AiConfig, AiMixer};
use serde_json::{json, Value};
use shared::plugins::{PluginDescriptor, PLUGIN_CATALOG};
use shared::{
    AiEngineerRequest, AiEngineerResponse, AudioAnalysisReport, EngineCommand, MeterSnapshot,
    TrackId, VocalChainParams,
};
use tauri::{ipc::Channel, Manager, State};

use crate::engine_state::EngineState;

#[tauri::command]
pub async fn send_command(state: State<'_, EngineState>, cmd: EngineCommand) -> Result<(), String> {
    state
        .run(move |audio| {
            audio
                .engine
                .send_command(cmd)
                .map_err(|error| error.to_string())
        })
        .await?
}

#[tauri::command]
pub async fn meters(state: State<'_, EngineState>) -> Result<MeterSnapshot, String> {
    state.run(|audio| audio.engine.meter_snapshot()).await
}

#[tauri::command]
pub async fn live_waveform(state: State<'_, EngineState>) -> Result<Option<Value>, String> {
    state.run(|audio| audio.waveform()).await
}

#[tauri::command]
pub async fn live_spectrum(state: State<'_, EngineState>) -> Result<Vec<f32>, String> {
    state
        .run(|audio| audio.engine.live_spectrum().to_vec())
        .await
}

#[tauri::command]
pub async fn eq_response(
    state: State<'_, EngineState>,
    params: VocalChainParams,
    enabled: bool,
) -> Result<Value, String> {
    let sample_rate = state.run(|audio| audio.engine.output_sample_rate()).await?;
    let frequencies_hz: Vec<_> = (0..=160)
        .map(|index| 20.0 * 1000_f32.powf(index as f32 / 160.0))
        .collect();
    let gain_db = if enabled && !params.bypass {
        dsp::eq_response_db(&params.clamped(), sample_rate as f32, &frequencies_hz)
    } else {
        vec![0.0; frequencies_hz.len()]
    };
    Ok(json!({ "frequencies_hz": frequencies_hz, "gain_db": gain_db, "sample_rate": sample_rate }))
}

#[tauri::command]
pub async fn clip_waveform(
    state: State<'_, EngineState>,
    track: TrackId,
) -> Result<Option<(f32, Vec<f32>)>, String> {
    state
        .run(move |audio| audio.engine.clip_waveform(track))
        .await
}

#[tauri::command]
pub async fn track_clips(
    state: State<'_, EngineState>,
    track: TrackId,
) -> Result<Vec<Value>, String> {
    state
        .run(move |audio| {
            audio
                .engine
                .track_clips(track)
                .into_iter()
                .map(|clip| {
                    json!({
                        "id": clip.id, "start_sec": clip.start_sec, "dur_sec": clip.dur_sec,
                        "peaks": clip.peaks, "name": clip.name,
                    })
                })
                .collect()
        })
        .await
}

#[tauri::command]
pub async fn plugin_meters(
    state: State<'_, EngineState>,
    track: TrackId,
) -> Result<Vec<Value>, String> {
    state
        .run(move |audio| {
            audio.engine.plugin_meters(track).into_iter().map(|(id, meter)| {
            json!({
                "id": id, "active": meter.active, "gain_reduction_db": meter.gain_reduction_db,
                "input_peak": meter.input_peak, "output_peak": meter.output_peak,
                "value_a": meter.value_a, "value_b": meter.value_b,
                "value_c": meter.value_c, "value_d": meter.value_d,
            })
        }).collect()
        })
        .await
}

#[tauri::command]
pub fn plugin_catalog() -> &'static [PluginDescriptor] {
    PLUGIN_CATALOG
}

#[tauri::command]
pub async fn project_snapshot(state: State<'_, EngineState>) -> Result<Value, String> {
    state.run(|audio| {
        let project = audio.engine.project_snapshot();
        let tracks: Vec<_> = project.tracks.into_iter().map(|track| {
            let clips: Vec<_> = track.clips.into_iter().map(|clip| json!({
                "id": clip.id, "start_sec": clip.start_sec, "dur_sec": clip.dur_sec, "name": clip.name,
            })).collect();
            json!({
                "id": track.id, "name": track.name, "kind": track.kind, "clips": clips,
                "params": track.params, "order": track.order, "device_enabled": track.device_enabled,
                "plugins": track.plugins, "plugin_latency_samples": track.plugin_latency_samples,
                "gain": track.gain, "reverb_send": track.reverb_send, "delay_send": track.delay_send,
                "enabled": track.enabled, "mute": track.mute, "solo": track.solo,
            })
        }).collect();
        json!({ "bpm": project.bpm, "tracks": tracks })
    }).await
}

#[tauri::command]
pub async fn analysis_input(
    state: State<'_, EngineState>,
    track: TrackId,
) -> Result<(u32, Vec<f32>), String> {
    state
        .run(move |audio| {
            audio
                .engine
                .analysis_input(track)
                .map_err(|error| error.to_string())
        })
        .await?
}

#[tauri::command]
pub async fn analyze_track(
    state: State<'_, EngineState>,
    track: TrackId,
) -> Result<AudioAnalysisReport, String> {
    let (sample_rate, samples) = analysis_input(state, track).await?;
    tauri::async_runtime::spawn_blocking(move || dsp::Analyzer::new(sample_rate).analyze(&samples))
        .await
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn ai_mix_full(req: shared::AiMixRequest) -> Result<shared::AiMixResponse, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mixer = AiMixer::new(AiConfig::from_env());
        mixer.suggest_mix(&req).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("AI mix task failed: {e}"))?
}

#[tauri::command]
pub async fn ai_chat(req: shared::AiChatRequest) -> Result<shared::AiChatResponse, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mixer = AiMixer::new(AiConfig::from_env());
        mixer.chat(&req).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("AI chat task failed: {e}"))?
}

#[tauri::command]
pub async fn ai_mix(req: AiEngineerRequest) -> Result<AiEngineerResponse, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut response = AiMixer::from_env()
            .suggest(&req)
            .map_err(|error| error.to_string())?;
        AiMixer::sanitize_params(&mut response.suggested_params);
        Ok(response)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn subscribe_telemetry(
    state: State<'_, EngineState>,
    channel: Channel<Value>,
) -> Result<u32, String> {
    state.run(move |audio| audio.subscribe(channel)).await
}

#[tauri::command]
pub async fn acknowledge_telemetry(state: State<'_, EngineState>, id: u32) -> Result<(), String> {
    state.run(move |audio| audio.acknowledge(id)).await
}

#[tauri::command]
pub async fn unsubscribe_telemetry(state: State<'_, EngineState>, id: u32) -> Result<(), String> {
    state.run(move |audio| audio.unsubscribe(id)).await
}

#[tauri::command]
pub async fn save_project(state: State<'_, EngineState>, path: PathBuf) -> Result<(), String> {
    state
        .run(move |audio| {
            audio
                .engine
                .save_project(&path)
                .map_err(|error| error.to_string())
        })
        .await?
}

#[tauri::command]
pub async fn load_project(state: State<'_, EngineState>, path: PathBuf) -> Result<(), String> {
    state
        .run(move |audio| {
            audio
                .engine
                .load_project(&path)
                .map_err(|error| error.to_string())
        })
        .await?
}

#[tauri::command]
pub async fn autosave_project(state: State<'_, EngineState>, path: PathBuf) -> Result<(), String> {
    let worker = state
        .run(move |audio| {
            audio
                .engine
                .autosave_project(&path)
                .map_err(|error| error.to_string())
        })
        .await??;
    tauri::async_runtime::spawn_blocking(move || {
        worker
            .join()
            .map_err(|_| "Autosave worker panicked".to_owned())?
            .map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn open_plugin_window(
    app: tauri::AppHandle,
    track: TrackId,
    device: u32,
    title: String,
) -> Result<(), String> {
    let device = device.min(6);
    let label = format!("plugin-{}-{}", track.0, device);
    if let Some(window) = app.get_webview_window(&label) {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        return Ok(());
    }
    let script = format!(
        "window.__OXIDE_PLUGIN__ = {{ device: {device}, track: {} }};",
        track.0
    );
    let (width, height) = match device {
        2 => (660.0, 380.0),
        4 => (540.0, 230.0),
        3 | 5 => (480.0, 220.0),
        _ => (420.0, 190.0),
    };
    tauri::WebviewWindowBuilder::new(
        &app,
        label,
        tauri::WebviewUrl::App("index.html".into()),
    )
    .title(title)
    .inner_size(width, height)
    .min_inner_size(380.0, 180.0)
    .resizable(true)
    .initialization_script(&script)
    .build()
    .map_err(|error| error.to_string())?;
    Ok(())
}
