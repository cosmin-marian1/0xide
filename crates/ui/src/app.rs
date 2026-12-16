use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Instant;

use ai_mixer::{AiConfig, AiError, AiMixer};
use audio_engine::SPECTRUM_BINS;
use egui::{
    Align, Color32, CornerRadius, Frame, Layout, Pos2, Rect, RichText, Sense, Shape, Stroke, Ui,
    Vec2,
};
use shared::{
    AiEngineerRequest, AiEngineerResponse, AuxBus, EngineCommand, MeterSnapshot, Provider, TrackId,
    TrackKind, VocalChainParams, WaveformPeaks, MAX_TRACKS,
};

use crate::browser::FileBrowser;
use crate::theme;

#[derive(Debug, Clone)]
pub struct UiClip {
    pub id: u64,
    pub start_sec: f32,
    pub dur_sec: f32,
    pub peaks: Vec<f32>,
    pub name: String,
}

#[derive(Debug, Clone, Copy)]
struct DraggingClip {
    clip_id: u64,
    source_track_idx: usize,
    grab_offset_sec: f32,
    current_track_idx: usize,
    current_start_sec: f32,
}

pub trait EngineBridge {
    fn send(&mut self, cmd: EngineCommand) -> Result<(), String>;
    fn meters(&mut self) -> MeterSnapshot;
    fn live_waveform(&mut self) -> Option<WaveformPeaks> {
        None
    }
    fn analysis_input(&mut self, track: TrackId) -> Result<(u32, Vec<f32>), String>;
    fn live_spectrum(&mut self) -> [f32; SPECTRUM_BINS] {
        [0.0; SPECTRUM_BINS]
    }
    fn clip_waveform(&mut self, _track: TrackId) -> Option<(f32, Vec<f32>)> {
        None
    }
    fn split_clip(&mut self, _track: TrackId, _clip_id: u64, _at_sec: f32) -> Result<(), String> {
        Ok(())
    }
    fn move_clip(
        &mut self,
        _clip_id: u64,
        _target_track: TrackId,
        _start_sec: f32,
    ) -> Result<(), String> {
        Ok(())
    }
    fn track_clips(&mut self, _track: TrackId) -> Option<Vec<UiClip>> {
        None
    }
}

#[derive(Default)]
pub struct MockEngineBridge {
    is_playing: bool,
    is_recording: bool,
    playhead_sec: f32,
    beat_gain_db: f32,
    vocal_gain_db: f32,
}

impl EngineBridge for MockEngineBridge {
    fn send(&mut self, cmd: EngineCommand) -> Result<(), String> {
        match cmd {
            EngineCommand::Play => self.is_playing = true,
            EngineCommand::Stop => {
                self.is_playing = false;
                self.is_recording = false;
                self.playhead_sec = 0.0;
            }
            EngineCommand::StartRecord | EngineCommand::StartTrackRecord(_) => {
                self.is_playing = true;
                self.is_recording = true;
            }
            EngineCommand::StopRecord => self.is_recording = false,
            EngineCommand::SetBeatGainDb(db) => self.beat_gain_db = db,
            EngineCommand::SetVocalGainDb(db) => self.vocal_gain_db = db,
            EngineCommand::LoadBeat(_)
            | EngineCommand::UpdateVocalParams(_)
            | EngineCommand::ExportWav(_)
            | EngineCommand::AddTrack { .. }
            | EngineCommand::RemoveTrack(_)
            | EngineCommand::LoadClip(_, _)
            | EngineCommand::SetTrackEnabled(_, _)
            | EngineCommand::SetTrackGainDb(_, _)
            | EngineCommand::SetTrackMute(_, _)
            | EngineCommand::SetTrackSolo(_, _)
            | EngineCommand::SetTrackParams(_, _)
            | EngineCommand::SetTrackOrder(_, _)
            | EngineCommand::SetTrackDeviceEnabled(_, _)
            | EngineCommand::SetTrackKind(_, _)
            | EngineCommand::SetInputMonitoring(_)
            | EngineCommand::SetTrackSend(_, _, _)
            | EngineCommand::Seek(_)
            | EngineCommand::ClearClip(_)
            | EngineCommand::SetClipTrim(_, _, _)
            | EngineCommand::DeleteClipRange(_, _, _)
            | EngineCommand::SplitClip { .. }
            | EngineCommand::MoveClip { .. } => {}
        }
        Ok(())
    }

    fn meters(&mut self) -> MeterSnapshot {
        if self.is_playing {
            self.playhead_sec += 1.0 / 30.0;
        }
        let base = if self.is_playing { 0.45 } else { 0.0 };
        let beat_scale = db_to_lin(self.beat_gain_db).min(1.0);
        let vocal_scale = db_to_lin(self.vocal_gain_db).min(1.0);
        MeterSnapshot {
            vocal_peak_l: (base * 0.85 * vocal_scale).clamp(0.0, 1.0),
            vocal_peak_r: (base * 0.82 * vocal_scale).clamp(0.0, 1.0),
            beat_peak_l: (base * beat_scale).clamp(0.0, 1.0),
            beat_peak_r: (base * 0.96 * beat_scale).clamp(0.0, 1.0),
            comp_gr_db: if self.is_playing { -3.2 } else { 0.0 },
            playhead_sec: self.playhead_sec,
            is_playing: self.is_playing,
            is_recording: self.is_recording,
            ..MeterSnapshot::default()
        }
    }

    fn analysis_input(&mut self, _track: TrackId) -> Result<(u32, Vec<f32>), String> {
        let sr = 48_000u32;
        let len = sr as usize;
        let mut buf = Vec::with_capacity(len);
        for i in 0..len {
            let t = i as f32 / sr as f32;
            let s = 0.2 * (std::f32::consts::TAU * 220.0 * t).sin()
                + 0.08 * (std::f32::consts::TAU * 3_000.0 * t).sin();
            buf.push(s);
        }
        Ok((sr, buf))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BottomMode {
    Chain,
    Mixer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ChainDevice {
    Hpf,
    Gate,
    Eq,
    DeEsser,
    Comp,
    Sat,
    Limiter,
}

impl ChainDevice {
    fn label(self) -> &'static str {
        match self {
            Self::Hpf => "HPF",
            Self::Gate => "Gate",
            Self::Eq => "EQ 6-Band",
            Self::DeEsser => "De-Esser",
            Self::Comp => "Compressor",
            Self::Sat => "Saturation",
            Self::Limiter => "Limiter",
        }
    }

    fn is_reorderable(self) -> bool {
        !matches!(self, Self::Sat | Self::Limiter)
    }

    fn mask_index(self) -> usize {
        match self {
            Self::Hpf => 0,
            Self::Gate => 1,
            Self::Eq => 2,
            Self::DeEsser => 3,
            Self::Comp => 4,
            Self::Sat => 5,
            Self::Limiter => 6,
        }
    }
}

fn track_kind_label(kind: TrackKind) -> &'static str {
    match kind {
        TrackKind::Audio => "AUD",
        TrackKind::Vocal => "VOC",
    }
}

#[derive(Debug, Clone)]
struct TrackView {
    id: usize,
    name: String,
    kind: TrackKind,
    enabled: bool,
    gain_db: f32,
    muted: bool,
    solo: bool,
    reverb_send: f32,
    delay_send: f32,
    clip_path: Option<PathBuf>,
    clip_dur_sec: f32,
    waveform: Vec<f32>,
    clips: Vec<UiClip>,
    params: VocalChainParams,
    chain_order: [ChainDevice; 5],
    active_plugins: Vec<ChainDevice>,
}

impl TrackView {
    fn new(id: usize, name: impl Into<String>) -> Self {
        let kind = if id == 2 {
            TrackKind::Vocal
        } else {
            TrackKind::Audio
        };
        Self {
            id,
            name: name.into(),
            kind,
            enabled: true,
            gain_db: 0.0,
            muted: false,
            solo: false,
            reverb_send: 0.0,
            delay_send: 0.0,
            clip_path: None,
            clip_dur_sec: 0.0,
            waveform: Vec::new(),
            clips: Vec::new(),
            params: if id == 2 { dsp::vocal() } else { dsp::neutral() },
            chain_order: [
                ChainDevice::Hpf,
                ChainDevice::Gate,
                ChainDevice::Eq,
                ChainDevice::DeEsser,
                ChainDevice::Comp,
            ],
            active_plugins: vec![
                ChainDevice::Hpf,
                ChainDevice::Gate,
                ChainDevice::Eq,
                ChainDevice::DeEsser,
                ChainDevice::Comp,
                ChainDevice::Sat,
                ChainDevice::Limiter,
            ],
        }
    }
}

pub struct OxideApp {
    engine: Box<dyn EngineBridge>,
    bpm: f32,
    input_monitoring: bool,
    export_path: String,
    tracks: Vec<TrackView>,
    selected_track: usize,
    timeline_zoom: f32,
    sidebar_open: bool,
    ai_drawer_open: bool,
    rack_open: bool,
    bottom_mode: BottomMode,
    selected_device: (TrackId, ChainDevice),
    open_plugin_windows: Vec<(TrackId, ChainDevice)>,
    browser: FileBrowser,
    selected_eq_band: usize,
    provider: Provider,
    model: String,
    base_url: String,
    ai_prompt: String,
    ai_explanation: String,
    ai_busy: bool,
    ai_rx: Option<Receiver<(usize, Result<AiEngineerResponse, AiError>)>>,
    status_line: String,
    smoothed_meters: MeterSnapshot,
    tap_times: Vec<Instant>,
    renaming_track: Option<usize>,
    rename_buf: String,
    spectrum_history: VecDeque<[f32; SPECTRUM_BINS]>,
    clip_selection: Option<(usize, f32, f32)>,
    drag_anchor: Option<(usize, f32)>,
    next_local_clip_id: u64,
    dragging_clip: Option<DraggingClip>,
}

impl OxideApp {
    pub fn new(engine: Box<dyn EngineBridge>) -> Self {
        let mut app = Self {
            engine,
            bpm: 128.0,
            input_monitoring: false,
            export_path: "export_mix.wav".to_owned(),
            tracks: vec![
                TrackView::new(1, "Track 1 (Beat)"),
                TrackView::new(2, "Track 2 (Vocal)"),
            ],
            selected_track: 1,
            timeline_zoom: 1.0,
            sidebar_open: false,
            ai_drawer_open: false,
            rack_open: true,
            bottom_mode: BottomMode::Chain,
            selected_device: (TrackId(1), ChainDevice::Eq),
            open_plugin_windows: Vec::new(),
            browser: FileBrowser::default(),
            selected_eq_band: 0,
            provider: Provider::Ollama,
            model: "llama3.2".to_owned(),
            base_url: String::new(),
            ai_prompt: "pop curat, voce clară în față".to_owned(),
            ai_explanation: "Apasă Analyze & Mix pentru o propunere de lanț vocal.".to_owned(),
            ai_busy: false,
            ai_rx: None,
            status_line: "Pregătit — Space: Play/Stop · R: Rec · M/S/B: Mute/Solo/Bypass".to_owned(),
            smoothed_meters: MeterSnapshot::default(),
            tap_times: Vec::new(),
            renaming_track: None,
            rename_buf: String::new(),
            spectrum_history: VecDeque::with_capacity(40),
            clip_selection: None,
            drag_anchor: None,
            next_local_clip_id: 1,
            dragging_clip: None,
        };
        app.push_vocal_params();
        app
    }

    fn send_engine(&mut self, cmd: EngineCommand, ok_status: Option<String>) {
        match self.engine.send(cmd) {
            Ok(()) => {
                if let Some(msg) = ok_status {
                    self.status_line = msg;
                }
            }
            Err(err) => {
                self.status_line = format!("Eroare engine: {err}");
            }
        }
    }

    fn current_params(&self) -> VocalChainParams {
        self.tracks
            .get(self.selected_track)
            .map(|t| t.params)
            .unwrap_or_else(dsp::neutral)
    }

    fn current_params_mut(&mut self) -> &mut VocalChainParams {
        let idx = self.selected_track.min(self.tracks.len().saturating_sub(1));
        &mut self.tracks[idx].params
    }

    fn push_track_params(&mut self, idx: usize) {
        let Some(track) = self.tracks.get_mut(idx) else {
            return;
        };
        let mut p = track.params;
        AiMixer::sanitize_params(&mut p);
        track.params = p;
        self.send_engine(EngineCommand::SetTrackParams(TrackId(idx as u32), p), None);
        if idx == 1 {
            self.send_engine(EngineCommand::UpdateVocalParams(p), None);
        }
    }

    fn push_vocal_params(&mut self) {
        let idx = self.selected_track.min(self.tracks.len().saturating_sub(1));
        self.push_track_params(idx);
    }

    fn set_track_send(&mut self, idx: usize, bus: AuxBus, level: f32) {
        let clamped = level.clamp(0.0, 1.0);
        if let Some(track) = self.tracks.get_mut(idx) {
            match bus {
                AuxBus::Reverb => track.reverb_send = clamped,
                AuxBus::Delay => track.delay_send = clamped,
            }
            self.send_engine(
                EngineCommand::SetTrackSend(TrackId(idx as u32), bus, clamped),
                None,
            );
        }
    }

    fn sync_track_gains(&mut self) {
        let cmds: Vec<EngineCommand> = self
            .tracks
            .iter()
            .enumerate()
            .flat_map(|(idx, t)| {
                let tid = TrackId(idx as u32);
                [
                    EngineCommand::SetTrackGainDb(tid, t.gain_db),
                    EngineCommand::SetTrackMute(tid, t.muted),
                    EngineCommand::SetTrackSolo(tid, t.solo),
                ]
            })
            .collect();
        for cmd in cmds {
            self.send_engine(cmd, None);
        }
    }

    fn load_wav_into_track(&mut self, track_idx: usize, path: PathBuf) {
        let (dur_sec, peaks) = sample_wav_preview(&path);
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| path.display().to_string());
        if let Some(track) = self.tracks.get_mut(track_idx) {
            track.clip_path = Some(path.clone());
            track.clip_dur_sec = dur_sec;
            track.waveform = peaks.clone();
            if dur_sec > 0.0 {
                let id = self.next_local_clip_id;
                self.next_local_clip_id += 1;
                track.clips = vec![UiClip {
                    id,
                    start_sec: 0.0,
                    dur_sec,
                    peaks,
                    name: name.clone(),
                }];
            } else {
                track.clips.clear();
            }
        }
        if track_idx == 0 {
            self.send_engine(
                EngineCommand::LoadBeat(path),
                Some(format!("Beat încărcat pe Track 1: {name}")),
            );
        } else {
            self.send_engine(
                EngineCommand::LoadClip(TrackId(track_idx as u32), path),
                Some(format!("Clip încărcat pe Track {}: {name}", track_idx + 1)),
            );
        }
        if self
            .tracks
            .get(track_idx)
            .is_some_and(|t| t.waveform.is_empty() || t.clips.is_empty())
        {
            self.refresh_track_waveform(track_idx);
        }
    }

    fn trigger_ai_mix(&mut self) {
        if self.ai_busy {
            return;
        }
        let sel_idx = self.selected_track.min(self.tracks.len().saturating_sub(1));
        let (sample_rate, samples) = match self.engine.analysis_input(TrackId(sel_idx as u32)) {
            Ok(data) if !data.1.is_empty() => data,
            Ok(_) => {
                let msg = "Nu există audio vocal înregistrat pentru analiză.".to_owned();
                self.ai_explanation = msg.clone();
                self.status_line = msg;
                return;
            }
            Err(err) => {
                self.ai_explanation = format!("Eroare analiză: {err}");
                self.status_line = format!("Eroare analiză: {err}");
                return;
            }
        };

        let provider = self.provider;
        let base_url = if self.base_url.trim().is_empty() {
            None
        } else {
            Some(self.base_url.trim().to_owned())
        };
        let model = self.model.trim().to_owned();
        let user_prompt = self.ai_prompt.trim().to_owned();
        let current_params = self.current_params();

        let (tx, rx) = mpsc::channel();
        self.ai_busy = true;
        self.status_line = "AI Engineer analizează vocea...".to_owned();
        self.ai_rx = Some(rx);

        thread::spawn(move || {
            let analysis = dsp::Analyzer::new(sample_rate).analyze(&samples);
            let req = AiEngineerRequest {
                provider,
                base_url,
                api_key: None,
                model,
                user_prompt,
                current_params,
                analysis: analysis.clone(),
            };
            let mixer = AiMixer::new(AiConfig::from_env());
            let result = match mixer.suggest(&req) {
                Ok(resp) => Ok(resp),
                Err(err) => Ok(AiEngineerResponse {
                    suggested_params: AiMixer::fallback(&analysis),
                    explanation: format!("Fallback offline aplicat pe analiza reală ({err})."),
                }),
            };
            let _ = tx.send((sel_idx, result));
        });
    }

    fn poll_ai_result(&mut self) {
        let Some(rx) = &self.ai_rx else {
            return;
        };
        if let Ok((target_idx, result)) = rx.try_recv() {
            self.ai_busy = false;
            self.ai_rx = None;
            match result {
                Ok(resp) => {
                    if let Some(track) = self.tracks.get_mut(target_idx) {
                        track.params = resp.suggested_params;
                        self.push_track_params(target_idx);
                        self.ai_explanation = resp.explanation;
                        self.status_line = "Parametrii AI au fost aplicați".to_owned();
                    } else {
                        self.status_line = "Pista țintă pentru AI nu mai există.".to_owned();
                    }
                }
                Err(err) => {
                    self.ai_explanation = format!("Eroare AI: {err}");
                    self.status_line = format!("Eroare AI: {err}");
                }
            }
        }
    }

    fn toggle_record(&mut self, is_recording: bool) {
        if is_recording {
            self.send_engine(
                EngineCommand::StopRecord,
                Some("Înregistrare oprită".to_owned()),
            );
        } else {
            let is_vocal = self
                .tracks
                .get(self.selected_track)
                .is_some_and(|t| t.kind == TrackKind::Vocal);
            if is_vocal {
                let idx = self.selected_track;
                let name = self.tracks[idx].name.clone();
                match self
                    .engine
                    .send(EngineCommand::StartTrackRecord(TrackId(idx as u32)))
                {
                    Ok(()) => {
                        self.tracks[idx].waveform.clear();
                        self.tracks[idx].clip_dur_sec = 0.0;
                        self.status_line = format!("Înregistrare activă pe {name}");
                    }
                    Err(err) => {
                        self.status_line = format!("Eroare engine: {err}");
                    }
                }
            } else {
                self.status_line =
                    "Selectează un track de tip VOC (sau comută AUD → VOC) pentru înregistrare."
                        .to_owned();
            }
        }
    }

    fn handle_tap_tempo(&mut self) {
        let now = Instant::now();
        if self
            .tap_times
            .last()
            .is_some_and(|prev| now.duration_since(*prev).as_secs_f32() > 2.0)
        {
            self.tap_times.clear();
        }
        self.tap_times.push(now);
        if self.tap_times.len() > 5 {
            self.tap_times.remove(0);
        }
        if self.tap_times.len() >= 2 {
            let total = self
                .tap_times
                .last()
                .unwrap()
                .duration_since(self.tap_times[0])
                .as_secs_f32();
            let intervals = (self.tap_times.len() - 1) as f32;
            if total > 0.05 {
                let bpm = (60.0 * intervals / total).clamp(40.0, 240.0);
                self.bpm = (bpm * 2.0).round() / 2.0;
                self.status_line = format!("Tap Tempo: {:.1} BPM", self.bpm);
            }
        }
    }

    fn smooth_meters(&mut self, raw: MeterSnapshot) -> (MeterSnapshot, bool) {
        let mut s = raw;
        let mut active = false;
        let mut step = |prev: f32, target: f32| -> f32 {
            let next = smooth_meter_val(prev, target);
            if next > 0.002 {
                active = true;
            }
            next
        };
        s.beat_peak_l = step(self.smoothed_meters.beat_peak_l, raw.beat_peak_l);
        s.beat_peak_r = step(self.smoothed_meters.beat_peak_r, raw.beat_peak_r);
        s.vocal_peak_l = step(self.smoothed_meters.vocal_peak_l, raw.vocal_peak_l);
        s.vocal_peak_r = step(self.smoothed_meters.vocal_peak_r, raw.vocal_peak_r);
        for i in 0..MAX_TRACKS {
            s.tracks[i].peak_l = step(self.smoothed_meters.tracks[i].peak_l, raw.tracks[i].peak_l);
            s.tracks[i].peak_r = step(self.smoothed_meters.tracks[i].peak_r, raw.tracks[i].peak_r);
        }
        self.smoothed_meters = s;
        (s, active)
    }

    fn refresh_track_waveform(&mut self, idx: usize) {
        let tid = TrackId(idx as u32);
        if let Some(clips) = self.engine.track_clips(tid) {
            if let Some(track) = self.tracks.get_mut(idx) {
                track.clip_dur_sec = clips
                    .iter()
                    .map(|c| c.start_sec + c.dur_sec)
                    .fold(0.0_f32, f32::max);
                track.clips = clips;
                if let Some(first) = track.clips.first() {
                    track.waveform = first.peaks.clone();
                } else {
                    track.waveform.clear();
                    track.clip_path = None;
                }
            }
            return;
        }
        if let Some((dur, peaks)) = self.engine.clip_waveform(tid) {
            if let Some(track) = self.tracks.get_mut(idx) {
                track.clip_dur_sec = dur;
                track.waveform = peaks.clone();
                let name = track
                    .clip_path
                    .as_ref()
                    .and_then(|p| p.file_name())
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| track.name.clone());
                let id = self.next_local_clip_id;
                self.next_local_clip_id += 1;
                track.clips = vec![UiClip {
                    id,
                    start_sec: 0.0,
                    dur_sec: dur,
                    peaks,
                    name,
                }];
            }
        } else if let Some(track) = self.tracks.get_mut(idx) {
            track.clip_dur_sec = 0.0;
            track.waveform.clear();
            track.clips.clear();
            track.clip_path = None;
        }
    }

    fn split_clip_at_playhead(&mut self, at_sec: f32) -> bool {
        let idx = self.selected_track.min(self.tracks.len().saturating_sub(1));
        let Some(clip_pos) = self.tracks.get(idx).and_then(|t| {
            t.clips
                .iter()
                .position(|c| at_sec > c.start_sec + 0.02 && at_sec < c.start_sec + c.dur_sec - 0.02)
        }) else {
            return false;
        };
        let clip_id = self.tracks[idx].clips[clip_pos].id;
        let tid = TrackId(idx as u32);
        if let Err(err) = self.engine.split_clip(tid, clip_id, at_sec) {
            self.status_line = format!("Split eșuat: {err}");
            return false;
        }
        if let Some(clips) = self.engine.track_clips(tid) {
            self.tracks[idx].clips = clips;
        } else {
            let orig = self.tracks[idx].clips.remove(clip_pos);
            let left_dur = (at_sec - orig.start_sec).max(0.01);
            let right_dur = (orig.dur_sec - left_dur).max(0.01);
            let frac = (left_dur / orig.dur_sec.max(0.001)).clamp(0.0, 1.0);
            let split_idx = ((orig.peaks.len() as f32 * frac).round() as usize)
                .min(orig.peaks.len());
            let left_peaks = orig.peaks[..split_idx].to_vec();
            let right_peaks = orig.peaks[split_idx..].to_vec();
            let right_id = self.next_local_clip_id;
            self.next_local_clip_id += 1;
            self.tracks[idx].clips.insert(
                clip_pos,
                UiClip {
                    id: orig.id,
                    start_sec: orig.start_sec,
                    dur_sec: left_dur,
                    peaks: left_peaks,
                    name: orig.name.clone(),
                },
            );
            self.tracks[idx].clips.insert(
                clip_pos + 1,
                UiClip {
                    id: right_id,
                    start_sec: at_sec,
                    dur_sec: right_dur,
                    peaks: right_peaks,
                    name: orig.name,
                },
            );
        }
        self.status_line = format!("Split clip la {at_sec:.2}s");
        true
    }

    fn move_clip_to_track(
        &mut self,
        clip_id: u64,
        source_idx: usize,
        target_idx: usize,
        start_sec: f32,
    ) -> bool {
        let clamped_start = start_sec.max(0.0);
        if source_idx >= self.tracks.len() || target_idx >= self.tracks.len() {
            return false;
        }
        let target_tid = TrackId(target_idx as u32);
        if let Err(err) = self.engine.move_clip(clip_id, target_tid, clamped_start) {
            self.status_line = format!("Mutare clip eșuată: {err}");
            return false;
        }
        let synced_src = self.engine.track_clips(TrackId(source_idx as u32));
        let synced_dst = self.engine.track_clips(target_tid);
        if let (Some(src_clips), Some(dst_clips)) = (synced_src, synced_dst) {
            self.tracks[source_idx].clips = src_clips;
            self.tracks[target_idx].clips = dst_clips;
        } else {
            let Some(pos) = self.tracks[source_idx]
                .clips
                .iter()
                .position(|c| c.id == clip_id)
            else {
                return false;
            };
            let mut clip = self.tracks[source_idx].clips.remove(pos);
            clip.start_sec = clamped_start;
            self.tracks[target_idx].clips.push(clip);
        }
        for i in [source_idx, target_idx] {
            self.tracks[i].clip_dur_sec = self.tracks[i]
                .clips
                .iter()
                .map(|c| c.start_sec + c.dur_sec)
                .fold(0.0_f32, f32::max);
        }
        self.status_line = format!(
            "Clip mutat pe Track {} la {clamped_start:.2}s",
            target_idx + 1
        );
        true
    }

    fn delete_selected_range(&mut self) {
        let Some((idx, a, b)) = self.clip_selection else {
            return;
        };
        if b - a <= 0.01 {
            return;
        }
        let tid = TrackId(idx as u32);
        self.send_engine(
            EngineCommand::DeleteClipRange(tid, a, b),
            Some(format!("Tăiat interval {a:.2}s–{b:.2}s")),
        );
        self.clip_selection = None;
        self.refresh_track_waveform(idx);
    }

    fn trim_selected_range(&mut self) {
        let Some((idx, a, b)) = self.clip_selection else {
            return;
        };
        if b - a <= 0.01 {
            return;
        }
        let tid = TrackId(idx as u32);
        self.send_engine(
            EngineCommand::SetClipTrim(tid, a, b),
            Some(format!("Trim la {a:.2}s–{b:.2}s")),
        );
        self.clip_selection = None;
        self.refresh_track_waveform(idx);
    }

    fn clear_selected_clip(&mut self) {
        let idx = self.selected_track.min(self.tracks.len().saturating_sub(1));
        let tid = TrackId(idx as u32);
        self.send_engine(
            EngineCommand::ClearClip(tid),
            Some(format!("Clip șters de pe Track {}", idx + 1)),
        );
        if self.clip_selection.is_some_and(|(s_idx, _, _)| s_idx == idx) {
            self.clip_selection = None;
        }
        self.refresh_track_waveform(idx);
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context, meters: MeterSnapshot) {
        if ctx.wants_keyboard_input() {
            return;
        }
        let (space, rec, mute, solo, bypass, esc, del) = ctx.input(|i| {
            (
                i.key_pressed(egui::Key::Space),
                i.key_pressed(egui::Key::R),
                i.key_pressed(egui::Key::M),
                i.key_pressed(egui::Key::S),
                i.key_pressed(egui::Key::B),
                i.key_pressed(egui::Key::Escape),
                i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace),
            )
        });
        if del {
            if self.clip_selection.is_some() {
                self.delete_selected_range();
            } else {
                self.clear_selected_clip();
            }
        }
        if space {
            if meters.is_playing {
                self.send_engine(EngineCommand::Stop, Some("Oprit (Space)".to_owned()));
            } else {
                self.send_engine(EngineCommand::Play, Some("Redare pornită (Space)".to_owned()));
            }
        }
        if rec {
            self.toggle_record(meters.is_recording);
        }
        if mute {
            if let Some(t) = self.tracks.get_mut(self.selected_track) {
                t.muted = !t.muted;
                let name = t.name.clone();
                let m = t.muted;
                self.sync_track_gains();
                self.status_line = format!("{name}: Mute {}", if m { "ON" } else { "OFF" });
            }
        }
        if solo {
            if let Some(t) = self.tracks.get_mut(self.selected_track) {
                t.solo = !t.solo;
                let name = t.name.clone();
                let s = t.solo;
                self.sync_track_gains();
                self.status_line = format!("{name}: Solo {}", if s { "ON" } else { "OFF" });
            }
        }
        if bypass {
            let idx = self.selected_track.min(self.tracks.len().saturating_sub(1));
            if let Some(t) = self.tracks.get_mut(idx) {
                t.params.bypass = !t.params.bypass;
                let b = t.params.bypass;
                let name = t.name.clone();
                self.push_track_params(idx);
                self.status_line = format!("{name}: A/B Bypass {}", if b { "ON" } else { "OFF" });
            }
        }
        if esc {
            self.ai_drawer_open = false;
            self.sidebar_open = false;
        }
    }

    fn render_transport(&mut self, ui: &mut Ui, meters: MeterSnapshot) {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("0xide")
                    .strong()
                    .size(18.0)
                    .color(theme::ACCENT_LILAC),
            );
            ui.separator();

            let play_btn = egui::Button::new(if meters.is_playing {
                "▶ Playing"
            } else {
                "▶ Play"
            })
            .fill(if meters.is_playing {
                theme::METER_SAFE.gamma_multiply(0.3)
            } else {
                theme::BG_WIDGET
            });
            if ui
                .add(play_btn)
                .on_hover_text("Play / Pause (Space)")
                .clicked()
            {
                self.send_engine(EngineCommand::Play, Some("Redare pornită".to_owned()));
            }

            if ui
                .button("■ Stop")
                .on_hover_text("Stop (Space)")
                .clicked()
            {
                self.send_engine(EngineCommand::Stop, Some("Oprit".to_owned()));
            }

            let rec_btn = egui::Button::new(if meters.is_recording {
                "■ Stop Rec"
            } else {
                "● Record"
            })
            .fill(if meters.is_recording {
                theme::METER_HOT.gamma_multiply(0.35)
            } else {
                theme::BG_WIDGET
            });
            if ui
                .add(rec_btn)
                .on_hover_text("Record pe track-ul VOC selectat (R)")
                .clicked()
            {
                self.toggle_record(meters.is_recording);
            }

            let mon_label = if self.input_monitoring {
                "Monitor: ON"
            } else {
                "Monitor: OFF"
            };
            let mon_btn = egui::Button::new(mon_label).fill(if self.input_monitoring {
                theme::METER_WARN.gamma_multiply(0.35)
            } else {
                theme::BG_WIDGET
            });
            if ui
                .add(mon_btn)
                .on_hover_text(
                    "Monitorizare microfon în căști (implicit OFF — pornește doar cu căști izolate ca să eviți microfonia)",
                )
                .clicked()
            {
                self.input_monitoring = !self.input_monitoring;
                let on = self.input_monitoring;
                self.send_engine(
                    EngineCommand::SetInputMonitoring(on),
                    Some(if on {
                        "⚠ Input Monitor PORNIT (risc de microfonie fără căști izolate)".to_owned()
                    } else {
                        "Input Monitor oprit".to_owned()
                    }),
                );
            }

            ui.separator();
            ui.label(RichText::new("BPM").small().color(theme::TEXT_SECONDARY));
            ui.add(
                egui::DragValue::new(&mut self.bpm)
                    .range(40.0..=240.0)
                    .speed(0.5)
                    .max_decimals(1),
            );
            if ui
                .small_button("Tap")
                .on_hover_text("Apasă ritmic de 2–4 ori pentru Tap Tempo")
                .clicked()
            {
                self.handle_tap_tempo();
            }

            ui.separator();
            let mins = (meters.playhead_sec / 60.0).floor() as u32;
            let secs = meters.playhead_sec % 60.0;
            let bar_beat = format_bar_beat(meters.playhead_sec, self.bpm);
            Frame::new()
                .fill(theme::BG_GLASS_DEEP)
                .corner_radius(CornerRadius::same(6))
                .inner_margin(egui::Margin::symmetric(8, 3))
                .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(bar_beat)
                                .monospace()
                                .strong()
                                .color(theme::ACCENT_LILAC),
                        );
                        ui.label(RichText::new("·").color(theme::TEXT_SECONDARY));
                        ui.label(
                            RichText::new(format!("{mins:02}:{secs:04.1}"))
                                .monospace()
                                .color(theme::TEXT_PRIMARY),
                        );
                    });
                });

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let ai_btn = egui::Button::new("✦ AI Engineer").fill(if self.ai_drawer_open {
                    theme::ACCENT_LILAC_DIM
                } else {
                    theme::BG_WIDGET
                });
                if ui.add(ai_btn).clicked() {
                    self.ai_drawer_open = !self.ai_drawer_open;
                }
                ui.separator();
                if ui.button("Export WAV").clicked() {
                    let path = PathBuf::from(self.export_path.trim());
                    let msg = format!("Export WAV -> {}", self.export_path);
                    self.send_engine(EngineCommand::ExportWav(path), Some(msg));
                }
                ui.add(
                    egui::TextEdit::singleline(&mut self.export_path)
                        .desired_width(132.0)
                        .hint_text("export.wav"),
                );
            });
        });
    }

    fn render_playlist(&mut self, ui: &mut Ui, meters: MeterSnapshot) {
        // Header bar: sidebar toggle arrow docked right of track header + timeline zoom
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Playlist")
                    .strong()
                    .size(14.0)
                    .color(theme::TEXT_PRIMARY),
            );
            let arrow = if self.sidebar_open { "◀ Files" } else { "▶ Files" };
            if ui
                .small_button(arrow)
                .on_hover_text("Deschide/închide Project Files")
                .clicked()
            {
                self.sidebar_open = !self.sidebar_open;
            }
            ui.separator();
            ui.label(RichText::new("Zoom").small().color(theme::TEXT_SECONDARY));
            ui.add(
                egui::Slider::new(&mut self.timeline_zoom, 0.5..=4.0)
                    .show_value(false)
                    .max_decimals(1),
            );
            ui.label(
                RichText::new(format!("{:.1}x", self.timeline_zoom))
                    .small()
                    .monospace()
                    .color(theme::TEXT_SECONDARY),
            );
            ui.separator();
            let has_sel = self
                .clip_selection
                .is_some_and(|(_, a, b)| b - a > 0.01);
            if ui
                .add_enabled(has_sel, egui::Button::new("✂ Cut Sel").small())
                .on_hover_text("Taie selecția curentă din clip (Delete)")
                .clicked()
            {
                self.delete_selected_range();
            }
            let can_split = self.tracks.get(self.selected_track).is_some_and(|t| {
                t.clips.iter().any(|c| {
                    meters.playhead_sec > c.start_sec + 0.02
                        && meters.playhead_sec < c.start_sec + c.dur_sec - 0.02
                })
            });
            if ui
                .add_enabled(can_split, egui::Button::new("✂ Split").small())
                .on_hover_text("Împarte clipul la linia verde (playhead) în 2 bucăți")
                .clicked()
            {
                self.split_clip_at_playhead(meters.playhead_sec);
            }
            if ui
                .add_enabled(has_sel, egui::Button::new("◫ Trim Sel").small())
                .on_hover_text("Păstrează doar selecția curentă (trim)")
                .clicked()
            {
                self.trim_selected_range();
            }
            let has_clip = self.tracks.get(self.selected_track).is_some_and(|t| {
                !t.clips.is_empty() || !t.waveform.is_empty() || t.clip_path.is_some()
            });
            if ui
                .add_enabled(has_clip, egui::Button::new("✕ Clear").small())
                .on_hover_text("Șterge clipul de pe track-ul selectat")
                .clicked()
            {
                self.clear_selected_clip();
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new("Click: seek · Split: taie la playhead · Drag clip: mută liber")
                        .small()
                        .color(theme::TEXT_SECONDARY),
                );
            });
        });

        ui.add_space(6.0);

        let mut gain_changed = false;
        let mut toggled_enabled: Option<(TrackId, bool)> = None;
        let mut toggled_kind: Option<(TrackId, TrackKind)> = None;
        let mut timeline_x_range: Option<(f32, f32)> = None;
        let mut timeline_y_range: Option<(f32, f32)> = None;
        let mut lane_rects: Vec<(usize, Rect)> = Vec::with_capacity(self.tracks.len());
        let track_count = self.tracks.len();
        let px_per_sec = 48.0 * self.timeline_zoom;
        let max_clip_dur = self
            .tracks
            .iter()
            .map(|t| {
                let clips_end = t
                    .clips
                    .iter()
                    .map(|c| c.start_sec + c.dur_sec)
                    .fold(0.0_f32, f32::max);
                t.clip_dur_sec.max(clips_end)
            })
            .fold(0.0_f32, f32::max);
        let timeline_dur_sec = max_clip_dur.max(meters.playhead_sec + 10.0).max(30.0);
        const TRACK_HEADER_W: f32 = 340.0;
        let min_lane_w = (ui.available_width() - TRACK_HEADER_W - 28.0).max(260.0);
        let lane_w = (timeline_dur_sec * px_per_sec).max(min_lane_w);
        let scroll_h = (ui.available_height() - 34.0).max(160.0);

        egui::ScrollArea::vertical()
            .id_salt("playlist_tracks_vscroll")
            .max_height(scroll_h)
            .show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    // Left column: pinned track headers (never scroll horizontally)
                    ui.vertical(|ui| {
                        ui.set_min_width(TRACK_HEADER_W);
                        ui.set_max_width(TRACK_HEADER_W);
                        for idx in 0..track_count {
                            let is_selected = self.selected_track == idx;
                            let (peak_l, peak_r) = track_meter_peaks(meters, idx);
                            let track = &mut self.tracks[idx];
                            let row_fill = if is_selected {
                                Color32::from_rgba_premultiplied(0x28, 0x20, 0x3D, 0xEC)
                            } else {
                                theme::BG_PANEL
                            };
                            let row_stroke = if is_selected {
                                Stroke::new(1.0_f32, theme::ACCENT_LILAC)
                            } else {
                                Stroke::new(1.0_f32, theme::BORDER_SUBTLE)
                            };

                            let frame_resp = Frame::new()
                                .fill(row_fill)
                                .corner_radius(CornerRadius::same(6))
                                .inner_margin(egui::Margin::symmetric(6, 6))
                                .stroke(row_stroke)
                                .show(ui, |ui| {
                                    ui.allocate_ui_with_layout(
                                        Vec2::new(TRACK_HEADER_W - 14.0, 44.0),
                                        Layout::left_to_right(Align::Center),
                                        |ui| {
                                            let en_label = if track.enabled { "●" } else { "○" };
                                            let en_color = if track.enabled {
                                                theme::METER_SAFE
                                            } else {
                                                theme::TEXT_SECONDARY
                                            };
                                            if ui
                                                .button(RichText::new(en_label).color(en_color))
                                                .on_hover_text("Activ / Inactiv")
                                                .clicked()
                                            {
                                                track.enabled = !track.enabled;
                                                toggled_enabled =
                                                    Some((TrackId(idx as u32), track.enabled));
                                                gain_changed = true;
                                            }

                                            let kind_btn = egui::Button::new(
                                                RichText::new(track_kind_label(track.kind))
                                                    .small()
                                                    .strong()
                                                    .color(if track.kind == TrackKind::Vocal {
                                                        theme::ACCENT_LILAC
                                                    } else {
                                                        theme::TEXT_SECONDARY
                                                    }),
                                            );
                                            if ui
                                                .add(kind_btn)
                                                .on_hover_text(
                                                    "Tip track: Vocal (VOC) / Audio (AUD)",
                                                )
                                                .clicked()
                                            {
                                                track.kind = match track.kind {
                                                    TrackKind::Audio => TrackKind::Vocal,
                                                    TrackKind::Vocal => TrackKind::Audio,
                                                };
                                                toggled_kind =
                                                    Some((TrackId(idx as u32), track.kind));
                                            }

                                            ui.allocate_ui_with_layout(
                                                Vec2::new(92.0, 24.0),
                                                Layout::left_to_right(Align::Center),
                                                |ui| {
                                                    ui.set_min_width(92.0);
                                                    ui.set_max_width(92.0);
                                                    if self.renaming_track == Some(idx) {
                                                        let resp = ui.add(
                                                            egui::TextEdit::singleline(
                                                                &mut self.rename_buf,
                                                            )
                                                            .desired_width(88.0),
                                                        );
                                                        let commit = resp.lost_focus()
                                                            || ui.input(|i| {
                                                                i.key_pressed(egui::Key::Enter)
                                                            });
                                                        let cancel = ui.input(|i| {
                                                            i.key_pressed(egui::Key::Escape)
                                                        });
                                                        if cancel {
                                                            self.renaming_track = None;
                                                        } else if commit {
                                                            let trimmed = self.rename_buf.trim();
                                                            if !trimmed.is_empty() {
                                                                track.name = trimmed.to_owned();
                                                            }
                                                            self.renaming_track = None;
                                                        }
                                                    } else {
                                                        let name_resp = ui
                                                            .add(
                                                                egui::Button::new(
                                                                    RichText::new(&track.name)
                                                                        .strong()
                                                                        .color(if track.enabled {
                                                                            theme::TEXT_PRIMARY
                                                                        } else {
                                                                            theme::TEXT_SECONDARY
                                                                        }),
                                                                )
                                                                .selected(is_selected)
                                                                .frame(is_selected)
                                                                .truncate(),
                                                            )
                                                            .on_hover_text(
                                                                "Click: selectează · Dublu-click: redenumește",
                                                            );
                                                        if name_resp.double_clicked() {
                                                            self.renaming_track = Some(idx);
                                                            self.rename_buf = track.name.clone();
                                                        } else if name_resp.clicked() {
                                                            self.selected_track = idx;
                                                        }
                                                    }
                                                },
                                            );

                                            if ui.toggle_value(&mut track.muted, "M").changed() {
                                                gain_changed = true;
                                            }
                                            if ui.toggle_value(&mut track.solo, "S").changed() {
                                                gain_changed = true;
                                            }
                                            if ui
                                                .add(
                                                    egui::DragValue::new(&mut track.gain_db)
                                                        .range(-48.0..=12.0)
                                                        .speed(0.2)
                                                        .suffix("dB"),
                                                )
                                                .changed()
                                            {
                                                gain_changed = true;
                                            }
                                            render_stereo_meter(ui, peak_l, peak_r);
                                        },
                                    );
                                });
                            if frame_resp.response.clicked() {
                                self.selected_track = idx;
                            }
                            ui.add_space(4.0);
                        }
                    });

                    // Right column: horizontal-only ScrollArea for inner timeline lanes + playhead
                    egui::ScrollArea::horizontal()
                        .id_salt("playlist_lanes_hscroll")
                        .show(ui, |ui| {
                            ui.vertical(|ui| {
                                for idx in 0..track_count {
                                    let is_selected = self.selected_track == idx;
                                    let track = &self.tracks[idx];
                                    let row_fill = if is_selected {
                                        Color32::from_rgba_premultiplied(0x28, 0x20, 0x3D, 0xEC)
                                    } else {
                                        theme::BG_PANEL
                                    };
                                    let row_stroke = if is_selected {
                                        Stroke::new(1.0_f32, theme::ACCENT_LILAC)
                                    } else {
                                        Stroke::new(1.0_f32, theme::BORDER_SUBTLE)
                                    };

                                    let mut seek_to: Option<f32> = None;
                                    Frame::new()
                                        .fill(row_fill)
                                        .corner_radius(CornerRadius::same(6))
                                        .inner_margin(egui::Margin::symmetric(6, 6))
                                        .stroke(row_stroke)
                                        .show(ui, |ui| {
                                            let (rect, lane_resp) = ui.allocate_exact_size(
                                                Vec2::new(lane_w, 44.0),
                                                Sense::click_and_drag(),
                                            );
                                            if lane_resp.clicked() {
                                                self.selected_track = idx;
                                                self.clip_selection = None;
                                                if let Some(pos) = lane_resp.interact_pointer_pos() {
                                                    let t = ((pos.x - rect.left()) / px_per_sec)
                                                        .max(0.0);
                                                    seek_to = Some(t);
                                                }
                                            }
                                            if lane_resp.drag_started() {
                                                self.selected_track = idx;
                                                if let Some(pos) = lane_resp.interact_pointer_pos() {
                                                    let t = ((pos.x - rect.left()) / px_per_sec)
                                                        .max(0.0);
                                                    if let Some(hit) = track.clips.iter().find(|c| {
                                                        t >= c.start_sec
                                                            && t <= c.start_sec + c.dur_sec
                                                    }) {
                                                        self.dragging_clip = Some(DraggingClip {
                                                            clip_id: hit.id,
                                                            source_track_idx: idx,
                                                            grab_offset_sec: (t - hit.start_sec)
                                                                .max(0.0),
                                                            current_track_idx: idx,
                                                            current_start_sec: hit.start_sec,
                                                        });
                                                        self.clip_selection = None;
                                                        self.drag_anchor = None;
                                                    } else {
                                                        self.drag_anchor = Some((idx, t));
                                                        self.clip_selection = Some((idx, t, t));
                                                    }
                                                }
                                            }
                                            if lane_resp.dragged() && self.dragging_clip.is_none() {
                                                if let (Some((a_idx, a_t)), Some(pos)) =
                                                    (self.drag_anchor, lane_resp.interact_pointer_pos())
                                                {
                                                    if a_idx == idx {
                                                        let b_t = ((pos.x - rect.left())
                                                            / px_per_sec)
                                                            .max(0.0);
                                                        self.clip_selection = Some((
                                                            idx,
                                                            a_t.min(b_t),
                                                            a_t.max(b_t),
                                                        ));
                                                    }
                                                }
                                            }
                                            if lane_resp.drag_stopped() {
                                                self.drag_anchor = None;
                                            }
                                            lane_rects.push((idx, rect));
                                            timeline_x_range = Some((rect.left(), rect.right()));
                                            timeline_y_range = Some(match timeline_y_range {
                                                Some((y0, y1)) => {
                                                    (y0.min(rect.top()), y1.max(rect.bottom()))
                                                }
                                                None => (rect.top(), rect.bottom()),
                                            });
                                            paint_timeline_lane(
                                                ui,
                                                rect,
                                                track,
                                                meters.playhead_sec,
                                                self.timeline_zoom,
                                                meters.is_recording
                                                    && track.kind == TrackKind::Vocal
                                                    && idx == self.selected_track,
                                                self.dragging_clip.map(|d| d.clip_id),
                                            );
                                            if let Some((sel_idx, a, b)) = self.clip_selection {
                                                if sel_idx == idx && b - a > 0.01 {
                                                    let sx0 = (rect.left() + a * px_per_sec)
                                                        .clamp(rect.left(), rect.right());
                                                    let sx1 = (rect.left() + b * px_per_sec)
                                                        .clamp(rect.left(), rect.right());
                                                    let sel_rect = Rect::from_min_max(
                                                        Pos2::new(sx0, rect.top()),
                                                        Pos2::new(sx1, rect.bottom()),
                                                    );
                                                    ui.painter().rect_filled(
                                                        sel_rect,
                                                        2.0,
                                                        theme::ACCENT_LILAC.gamma_multiply(0.28),
                                                    );
                                                    ui.painter().rect_stroke(
                                                        sel_rect,
                                                        2.0,
                                                        Stroke::new(1.0_f32, theme::ACCENT_LILAC),
                                                        egui::StrokeKind::Inside,
                                                    );
                                                }
                                            }
                                        });
                                    if let Some(t) = seek_to {
                                        self.send_engine(
                                            EngineCommand::Seek(t),
                                            Some(format!("Seek la {t:.2}s")),
                                        );
                                    }
                                    ui.add_space(4.0);
                                }

                                // Update & paint active clip drag across tracks
                                if let Some(mut drag) = self.dragging_clip {
                                    let primary_down = ui.input(|i| i.pointer.primary_down());
                                    if let (Some((x0, _)), Some(pos)) = (
                                        timeline_x_range,
                                        ui.input(|i| i.pointer.interact_pos()),
                                    ) {
                                        drag.current_start_sec =
                                            ((pos.x - x0) / px_per_sec - drag.grab_offset_sec)
                                                .max(0.0);
                                        if let Some((hit_idx, _)) = lane_rects
                                            .iter()
                                            .find(|(_, r)| pos.y >= r.top() && pos.y <= r.bottom())
                                        {
                                            drag.current_track_idx = *hit_idx;
                                        }
                                    }
                                    if let Some((_, target_rect)) = lane_rects
                                        .iter()
                                        .find(|(i, _)| *i == drag.current_track_idx)
                                    {
                                        if let Some(clip) = self
                                            .tracks
                                            .get(drag.source_track_idx)
                                            .and_then(|t| {
                                                t.clips.iter().find(|c| c.id == drag.clip_id)
                                            })
                                        {
                                            paint_clip_block(
                                                ui.painter_at(*target_rect),
                                                *target_rect,
                                                clip,
                                                drag.current_start_sec,
                                                px_per_sec,
                                                theme::METER_SAFE,
                                                true,
                                            );
                                        }
                                    }
                                    if primary_down {
                                        self.dragging_clip = Some(drag);
                                    } else {
                                        self.dragging_clip = None;
                                        self.move_clip_to_track(
                                            drag.clip_id,
                                            drag.source_track_idx,
                                            drag.current_track_idx,
                                            drag.current_start_sec,
                                        );
                                    }
                                }

                                // Global FL Studio-style vertical playhead line across all track lanes
                                if let (Some((x0, x1)), Some((y0, y1))) =
                                    (timeline_x_range, timeline_y_range)
                                {
                                    let ph_x =
                                        (x0 + meters.playhead_sec * px_per_sec).clamp(x0, x1);
                                    let painter = ui.painter();
                                    painter.line_segment(
                                        [Pos2::new(ph_x, y0 - 4.0), Pos2::new(ph_x, y1)],
                                        Stroke::new(2.0_f32, theme::METER_SAFE),
                                    );
                                    painter.add(Shape::convex_polygon(
                                        vec![
                                            Pos2::new(ph_x - 5.0, y0 - 8.0),
                                            Pos2::new(ph_x + 5.0, y0 - 8.0),
                                            Pos2::new(ph_x, y0 - 1.0),
                                        ],
                                        theme::METER_SAFE,
                                        Stroke::NONE,
                                    ));
                                    if meters.is_playing {
                                        ui.scroll_to_rect(
                                            Rect::from_center_size(
                                                Pos2::new(ph_x, y0),
                                                Vec2::new(80.0, 20.0),
                                            ),
                                            None,
                                        );
                                    }
                                }
                            });
                        });
                });
            });

        ui.add_space(4.0);
        let can_add = self.tracks.len() < MAX_TRACKS;
        if ui
            .add_enabled(can_add, egui::Button::new("+ Add Track"))
            .on_disabled_hover_text(format!("Limită maximă de {MAX_TRACKS} track-uri atinsă"))
            .clicked()
            && can_add
        {
            let track_idx = self.tracks.len();
            let next_id = track_idx + 1;
            let name = format!("Track {next_id}");
            self.tracks.push(TrackView::new(next_id, name.clone()));
            self.send_engine(
                EngineCommand::AddTrack {
                    id: TrackId(track_idx as u32),
                    name,
                    kind: TrackKind::Audio,
                },
                Some(format!("Track {next_id} adăugat")),
            );
        }

        if let Some((tid, en)) = toggled_enabled {
            self.send_engine(EngineCommand::SetTrackEnabled(tid, en), None);
        }

        if let Some((tid, kind)) = toggled_kind {
            self.send_engine(EngineCommand::SetTrackKind(tid, kind), None);
        }

        if gain_changed {
            self.sync_track_gains();
        }
    }

    fn render_bottom_rack(&mut self, ui: &mut Ui, meters: MeterSnapshot) {
        let mut params_changed = false;
        let track_name = self
            .tracks
            .get(self.selected_track)
            .map(|t| t.name.clone())
            .unwrap_or_else(|| "Track".to_owned());

        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.bottom_mode, BottomMode::Chain, "Chain");
            ui.selectable_value(&mut self.bottom_mode, BottomMode::Mixer, "Mixer");
            ui.separator();
            ui.label(
                RichText::new(&track_name)
                    .strong()
                    .color(theme::ACCENT_LILAC),
            );

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.small_button("▼ Hide").clicked() {
                    self.rack_open = false;
                }
                if self.bottom_mode == BottomMode::Chain {
                    if ui
                        .small_button("Podcast")
                        .on_hover_text("Preset broadcast/podcast: voce caldă, compresie 3:1, gate strâns")
                        .clicked()
                    {
                        *self.current_params_mut() = podcast_preset();
                        self.status_line = "Preset Podcast aplicat".to_owned();
                        params_changed = true;
                    }
                    if ui.small_button("Neutral").clicked() {
                        *self.current_params_mut() = dsp::neutral();
                        self.status_line = "Preset Neutral aplicat".to_owned();
                        params_changed = true;
                    }
                    if ui.small_button("Vocal").clicked() {
                        *self.current_params_mut() = dsp::vocal();
                        self.status_line = "Preset Vocal aplicat".to_owned();
                        params_changed = true;
                    }
                    let is_bypassed = self.current_params().bypass;
                    let bypass_label = if is_bypassed {
                        "A/B Bypass: ON"
                    } else {
                        "A/B Bypass: OFF"
                    };
                    let bypass_btn = egui::Button::new(bypass_label).fill(if is_bypassed {
                        theme::METER_WARN.gamma_multiply(0.3)
                    } else {
                        theme::BG_WIDGET
                    });
                    if ui.add(bypass_btn).clicked() {
                        let p = self.current_params_mut();
                        p.bypass = !p.bypass;
                        params_changed = true;
                    }
                }
            });
        });

        ui.separator();

        match self.bottom_mode {
            BottomMode::Chain => {
                params_changed |= self.render_chain_mode(ui, meters);
            }
            BottomMode::Mixer => {
                self.render_mixer_mode(ui, meters);
            }
        }

        if params_changed {
            self.push_vocal_params();
        }
    }

    fn render_chain_mode(&mut self, ui: &mut Ui, meters: MeterSnapshot) -> bool {
        let mut changed = false;

        // Horizontal reorderable device strip (Ableton-style)
        let mut swap: Option<(usize, usize)> = None;
        egui::ScrollArea::horizontal()
            .id_salt("chain_slots_strip")
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let sel_idx = self.selected_track.min(self.tracks.len().saturating_sub(1));
                    let sel_tid = TrackId(sel_idx as u32);
                    let chain_order = self.tracks[sel_idx].chain_order;
                    for (idx, dev) in chain_order.into_iter().enumerate() {
                        let selected = self.selected_device == (sel_tid, dev);
                        let frame = Frame::new()
                            .fill(if selected {
                                theme::ACCENT_LILAC_DIM.gamma_multiply(0.55)
                            } else {
                                theme::BG_WIDGET
                            })
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(egui::Margin::symmetric(8, 4))
                            .stroke(Stroke::new(
                                1.0_f32,
                                if selected {
                                    theme::ACCENT_LILAC
                                } else {
                                    theme::BORDER_SUBTLE
                                },
                            ));
                        frame.show(ui, |ui| {
                            ui.horizontal(|ui| {
                                if dev.is_reorderable() && idx > 0 && ui.small_button("‹").clicked()
                                {
                                    swap = Some((idx, idx - 1));
                                }
                                if ui
                                    .selectable_label(
                                        selected,
                                        RichText::new(format!("{}. {}", idx + 1, dev.label()))
                                            .strong(),
                                    )
                                    .clicked()
                                {
                                    self.selected_device = (sel_tid, dev);
                                }
                                if ui
                                    .small_button("↗")
                                    .on_hover_text("Deschide plugin în fereastră pop-up")
                                    .clicked()
                                {
                                    self.open_plugin_popup(sel_tid, dev);
                                }
                                if dev.is_reorderable()
                                    && idx + 1 < chain_order.len()
                                    && ui.small_button("›").clicked()
                                {
                                    swap = Some((idx, idx + 1));
                                }
                            });
                        });
                    }
                    ui.separator();
                    for fixed in [ChainDevice::Sat, ChainDevice::Limiter] {
                        let selected = self.selected_device == (sel_tid, fixed);
                        if ui
                            .selectable_label(selected, RichText::new(fixed.label()).strong())
                            .clicked()
                        {
                            self.selected_device = (sel_tid, fixed);
                        }
                        if ui
                            .small_button("↗")
                            .on_hover_text("Deschide plugin în fereastră pop-up")
                            .clicked()
                        {
                            self.open_plugin_popup(sel_tid, fixed);
                        }
                    }
                });
            });

        if let Some((a, b)) = swap {
            let sel_idx = self.selected_track.min(self.tracks.len().saturating_sub(1));
            self.tracks[sel_idx].chain_order.swap(a, b);
            let order = self.tracks[sel_idx].chain_order;
            let order_ids = order.map(|d| d.mask_index() as u8);
            self.send_engine(
                EngineCommand::SetTrackOrder(TrackId(sel_idx as u32), order_ids),
                Some(format!(
                    "Ordine lanț: {}",
                    order.map(ChainDevice::label).join(" → ")
                )),
            );
        }

        ui.add_space(6.0);

        // Focused single-device editor (per-track params)
        let sel_idx = self.selected_track.min(self.tracks.len().saturating_sub(1));
        let sel_tid = TrackId(sel_idx as u32);
        let dev = if self.selected_device.0 == sel_tid {
            self.selected_device.1
        } else {
            ChainDevice::Eq
        };
        let _ = meters;
        changed |= self.render_device_controls(ui, sel_idx, dev);

        changed
    }

    fn render_mixer_mode(&mut self, ui: &mut Ui, meters: MeterSnapshot) {
        let mut gain_changed = false;
        let mut send_changes: Vec<(usize, AuxBus, f32)> = Vec::new();
        let count = self.tracks.len();
        egui::ScrollArea::horizontal()
            .id_salt("mixer_strips_scroll")
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    for idx in 0..count {
                        let is_selected = self.selected_track == idx;
                        let (peak_l, peak_r) = track_meter_peaks(meters, idx);
                        let track = &mut self.tracks[idx];
                        Frame::new()
                            .fill(if is_selected {
                                Color32::from_rgba_premultiplied(0x28, 0x20, 0x3D, 0xEC)
                            } else {
                                theme::BG_WIDGET
                            })
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(egui::Margin::same(8))
                            .stroke(Stroke::new(
                                1.0_f32,
                                if is_selected {
                                    theme::ACCENT_LILAC
                                } else {
                                    theme::BORDER_SUBTLE
                                },
                            ))
                            .show(ui, |ui| {
                                ui.set_width(96.0);
                                ui.vertical_centered(|ui| {
                                    if ui
                                        .selectable_label(
                                            is_selected,
                                            RichText::new(format!("Trk {}", track.id)).strong(),
                                        )
                                        .clicked()
                                    {
                                        self.selected_track = idx;
                                    }
                                    ui.add(
                                        egui::Slider::new(&mut track.gain_db, -48.0..=12.0)
                                            .vertical()
                                            .show_value(false),
                                    );
                                    ui.label(
                                        RichText::new(format!("{:+.1} dB", track.gain_db))
                                            .small()
                                            .monospace(),
                                    );
                                    render_stereo_meter(ui, peak_l, peak_r);
                                    ui.horizontal(|ui| {
                                        if ui.toggle_value(&mut track.muted, "M").changed() {
                                            gain_changed = true;
                                        }
                                        if ui.toggle_value(&mut track.solo, "S").changed() {
                                            gain_changed = true;
                                        }
                                    });
                                    ui.horizontal(|ui| {
                                        let mut rev_pct = track.reverb_send * 100.0;
                                        if ui
                                            .add(
                                                egui::DragValue::new(&mut rev_pct)
                                                    .range(0.0..=100.0)
                                                    .speed(1.0)
                                                    .prefix("R ")
                                                    .suffix("%")
                                                    .max_decimals(0),
                                            )
                                            .on_hover_text("Reverb Aux Send (0–100%)")
                                            .changed()
                                        {
                                            send_changes.push((idx, AuxBus::Reverb, rev_pct / 100.0));
                                        }
                                        let mut dly_pct = track.delay_send * 100.0;
                                        if ui
                                            .add(
                                                egui::DragValue::new(&mut dly_pct)
                                                    .range(0.0..=100.0)
                                                    .speed(1.0)
                                                    .prefix("D ")
                                                    .suffix("%")
                                                    .max_decimals(0),
                                            )
                                            .on_hover_text("Delay Aux Send (0–100%)")
                                            .changed()
                                        {
                                            send_changes.push((idx, AuxBus::Delay, dly_pct / 100.0));
                                        }
                                    });
                                });
                            });
                    }

                    ui.separator();

                    // Plugin slots rack for the selected track (click to open floating pop-up)
                    Frame::new()
                        .fill(theme::BG_WIDGET)
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(egui::Margin::same(8))
                        .stroke(Stroke::new(1.0_f32, theme::GLASS_RIM))
                        .show(ui, |ui| {
                            ui.set_min_width(190.0);
                            ui.vertical(|ui| {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new("Plugin Slots")
                                            .strong()
                                            .color(theme::ACCENT_LILAC),
                                    );
                                    let sel_idx =
                                        self.selected_track.min(self.tracks.len().saturating_sub(1));
                                    ui.menu_button("+ Add", |ui| {
                                        for dev in [
                                            ChainDevice::Hpf,
                                            ChainDevice::Gate,
                                            ChainDevice::Eq,
                                            ChainDevice::DeEsser,
                                            ChainDevice::Comp,
                                            ChainDevice::Sat,
                                            ChainDevice::Limiter,
                                        ] {
                                            if !self.tracks[sel_idx].active_plugins.contains(&dev)
                                                && ui.button(dev.label()).clicked()
                                            {
                                                self.tracks[sel_idx].active_plugins.push(dev);
                                                let mut mask = [false; 7];
                                                for d in &self.tracks[sel_idx].active_plugins {
                                                    mask[d.mask_index()] = true;
                                                }
                                                self.send_engine(
                                                    EngineCommand::SetTrackDeviceEnabled(
                                                        TrackId(sel_idx as u32),
                                                        mask,
                                                    ),
                                                    None,
                                                );
                                                self.open_plugin_popup(
                                                    TrackId(sel_idx as u32),
                                                    dev,
                                                );
                                                ui.close_menu();
                                            }
                                        }
                                    });
                                });
                                ui.add_space(4.0);
                                let mut remove_idx = None;
                                let sel_idx =
                                    self.selected_track.min(self.tracks.len().saturating_sub(1));
                                let sel_tid = TrackId(sel_idx as u32);
                                let plugins = self.tracks[sel_idx].active_plugins.clone();
                                egui::ScrollArea::vertical()
                                    .id_salt("mixer_plugin_slots")
                                    .max_height(115.0)
                                    .show(ui, |ui| {
                                        for (slot_idx, dev) in plugins.into_iter().enumerate() {
                                            let is_open =
                                                self.open_plugin_windows.contains(&(sel_tid, dev));
                                            ui.horizontal(|ui| {
                                                let btn = egui::Button::new(
                                                    RichText::new(format!(
                                                        "{}. {}",
                                                        slot_idx + 1,
                                                        dev.label()
                                                    ))
                                                    .color(if is_open {
                                                        theme::ACCENT_LILAC
                                                    } else {
                                                        theme::TEXT_PRIMARY
                                                    }),
                                                )
                                                .min_size(Vec2::new(135.0, 22.0));
                                                if ui
                                                    .add(btn)
                                                    .on_hover_text("Click pentru pop-up plugin")
                                                    .clicked()
                                                {
                                                    self.open_plugin_popup(sel_tid, dev);
                                                }
                                                if ui
                                                    .small_button("✕")
                                                    .on_hover_text("Scoate plugin din slot")
                                                    .clicked()
                                                {
                                                    remove_idx = Some(slot_idx);
                                                }
                                            });
                                        }
                                    });
                                if let Some(idx) = remove_idx {
                                    let removed = self.tracks[sel_idx].active_plugins.remove(idx);
                                    self.open_plugin_windows
                                        .retain(|&key| key != (sel_tid, removed));
                                    let mut mask = [false; 7];
                                    for d in &self.tracks[sel_idx].active_plugins {
                                        mask[d.mask_index()] = true;
                                    }
                                    self.send_engine(
                                        EngineCommand::SetTrackDeviceEnabled(
                                            TrackId(sel_idx as u32),
                                            mask,
                                        ),
                                        None,
                                    );
                                }
                            });
                        });
                });
            });
        if gain_changed {
            self.sync_track_gains();
        }
        for (idx, bus, level) in send_changes {
            self.set_track_send(idx, bus, level);
        }
    }

    fn open_plugin_popup(&mut self, tid: TrackId, dev: ChainDevice) {
        let key = (tid, dev);
        if !self.open_plugin_windows.contains(&key) {
            self.open_plugin_windows.push(key);
        }
        self.selected_device = key;
    }

    fn render_plugin_popups(&mut self, ctx: &egui::Context) {
        let open_list = self.open_plugin_windows.clone();
        let mut to_close = Vec::new();
        let mut changed_tracks = Vec::new();
        for (tid, dev) in open_list {
            let track_idx = tid.0 as usize;
            let Some(track_name) = self.tracks.get(track_idx).map(|t| t.name.clone()) else {
                to_close.push((tid, dev));
                continue;
            };
            let mut open = true;
            let mut changed = false;
            egui::Window::new(format!("{track_name} — {}", dev.label()))
                .id(egui::Id::new(("plugin_popup", tid.0, dev as usize)))
                .open(&mut open)
                .resizable(true)
                .default_width(420.0)
                .show(ctx, |ui| {
                    changed |= self.render_device_controls(ui, track_idx, dev);
                });
            if changed && !changed_tracks.contains(&track_idx) {
                changed_tracks.push(track_idx);
            }
            if !open {
                to_close.push((tid, dev));
            }
        }
        for track_idx in changed_tracks {
            self.push_track_params(track_idx);
        }
        if !to_close.is_empty() {
            self.open_plugin_windows
                .retain(|key| !to_close.contains(key));
        }
    }

    fn render_device_controls(&mut self, ui: &mut Ui, track_idx: usize, dev: ChainDevice) -> bool {
        let mut changed = false;
        let idx = track_idx.min(self.tracks.len().saturating_sub(1));
        let params = &mut self.tracks[idx].params;
        match dev {
            ChainDevice::Hpf => {
                changed |= ui
                    .add(
                        egui::Slider::new(&mut params.hpf_hz, 20.0..=250.0)
                            .logarithmic(true)
                            .text("HPF Cutoff (Hz)"),
                    )
                    .changed();
            }
            ChainDevice::Gate => {
                changed |= ui
                    .add(
                        egui::Slider::new(&mut params.gate_thresh_db, -80.0..=-10.0)
                            .text("Threshold (dB)"),
                    )
                    .changed();
            }
            ChainDevice::Eq => {
                changed |= render_eq_curve(
                    ui,
                    params,
                    &mut self.selected_eq_band,
                    &self.spectrum_history,
                );
                ui.horizontal(|ui| {
                    for idx in 0..params.eq_bands.len() {
                        if ui
                            .selectable_label(self.selected_eq_band == idx, format!("B{}", idx + 1))
                            .clicked()
                        {
                            self.selected_eq_band = idx;
                        }
                    }
                });
                let band = &mut params.eq_bands[self.selected_eq_band];
                changed |= ui.checkbox(&mut band.enabled, "Enabled").changed();
                changed |= ui
                    .add(
                        egui::Slider::new(&mut band.freq_hz, 20.0..=20_000.0)
                            .logarithmic(true)
                            .text("Freq (Hz)"),
                    )
                    .changed();
                changed |= ui
                    .add(egui::Slider::new(&mut band.gain_db, -18.0..=18.0).text("Gain (dB)"))
                    .changed();
                changed |= ui
                    .add(egui::Slider::new(&mut band.q, 0.3..=10.0).text("Q"))
                    .changed();
            }
            ChainDevice::DeEsser => {
                changed |= ui
                    .add(
                        egui::Slider::new(&mut params.deess_freq_hz, 4_000.0..=10_000.0)
                            .text("Freq (Hz)"),
                    )
                    .changed();
                changed |= ui
                    .add(
                        egui::Slider::new(&mut params.deess_thresh_db, -40.0..=0.0)
                            .text("Threshold (dB)"),
                    )
                    .changed();
            }
            ChainDevice::Comp => {
                changed |= ui
                    .add(
                        egui::Slider::new(&mut params.comp_thresh_db, -40.0..=0.0)
                            .text("Threshold (dB)"),
                    )
                    .changed();
                changed |= ui
                    .add(egui::Slider::new(&mut params.comp_ratio, 1.0..=12.0).text("Ratio"))
                    .changed();
                changed |= ui
                    .add(
                        egui::Slider::new(&mut params.comp_attack_ms, 0.5..=80.0)
                            .text("Attack (ms)"),
                    )
                    .changed();
                changed |= ui
                    .add(
                        egui::Slider::new(&mut params.comp_release_ms, 20.0..=500.0)
                            .text("Release (ms)"),
                    )
                    .changed();
                changed |= ui
                    .add(
                        egui::Slider::new(&mut params.comp_makeup_db, -6.0..=18.0)
                            .text("Makeup (dB)"),
                    )
                    .changed();
            }
            ChainDevice::Sat => {
                changed |= ui
                    .add(egui::Slider::new(&mut params.sat_drive, 0.0..=1.0).text("Drive"))
                    .changed();
                changed |= ui
                    .add(egui::Slider::new(&mut params.sat_mix, 0.0..=1.0).text("Mix"))
                    .changed();
            }
            ChainDevice::Limiter => {
                changed |= ui
                    .add(
                        egui::Slider::new(&mut params.limiter_ceiling_db, -6.0..=-0.1)
                            .text("True-Peak Ceiling (dB)"),
                    )
                    .changed();
            }
        }
        changed
    }

    fn render_ai_panel(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("AI Engineer")
                    .strong()
                    .size(15.0)
                    .color(theme::ACCENT_LILAC),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.small_button("✕").clicked() {
                    self.ai_drawer_open = false;
                }
            });
        });
        ui.label(
            RichText::new("Analizează vocea și propune parametri DSP editabili.")
                .small()
                .color(theme::TEXT_SECONDARY),
        );
        ui.add_space(8.0);

        ui.label("Provider");
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.provider, Provider::Ollama, "Ollama (local)");
            ui.selectable_value(
                &mut self.provider,
                Provider::OpenAiCompatible,
                "OpenAI-compatible",
            );
        });

        ui.add_space(6.0);
        ui.label("Model");
        ui.text_edit_singleline(&mut self.model);

        ui.add_space(4.0);
        ui.label("Base URL (opțional)");
        ui.add(
            egui::TextEdit::singleline(&mut self.base_url)
                .hint_text("http://localhost:11434/v1"),
        );

        ui.add_space(8.0);
        ui.label("Stil / Prompt");
        ui.horizontal_wrapped(|ui| {
            for preset in ["trap agresiv", "pop curat", "podcast"] {
                if ui.small_button(preset).clicked() {
                    self.ai_prompt = preset.to_owned();
                }
            }
        });
        ui.add(
            egui::TextEdit::multiline(&mut self.ai_prompt)
                .desired_rows(3)
                .desired_width(f32::INFINITY),
        );

        ui.add_space(8.0);
        let btn_text = if self.ai_busy {
            "Analyzing..."
        } else {
            "Analyze & Mix"
        };
        let analyze_btn =
            egui::Button::new(RichText::new(btn_text).strong().color(theme::BG_CANVAS))
                .fill(theme::ACCENT_LILAC)
                .min_size(Vec2::new(ui.available_width(), 34.0));
        if ui.add_enabled(!self.ai_busy, analyze_btn).clicked() {
            self.trigger_ai_mix();
        }

        ui.add_space(10.0);
        ui.label(RichText::new("Explicație").strong());
        panel_frame().show(ui, |ui| {
            ui.label(RichText::new(&self.ai_explanation).color(theme::TEXT_SECONDARY));
        });
    }
}

impl eframe::App for OxideApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_ai_result();
        let raw_meters = self.engine.meters();
        let (meters, meters_active) = self.smooth_meters(raw_meters);
        if meters.is_playing || meters.is_recording {
            let spec = self.engine.live_spectrum();
            self.spectrum_history.push_front(spec);
            if self.spectrum_history.len() > 40 {
                self.spectrum_history.pop_back();
            }
        }
        self.handle_shortcuts(ctx, meters);

        // Pull live recording waveform from engine (#3 / C3)
        if let Some(live) = self.engine.live_waveform() {
            let tid = live.track.0 as usize;
            if let Some(track) = self.tracks.get_mut(tid) {
                let count = live.len.min(live.peaks.len());
                track.waveform.clear();
                track.waveform.extend_from_slice(&live.peaks[..count]);
                if live.sample_rate > 0 {
                    track.clip_dur_sec = live.frame_count as f32 / live.sample_rate as f32;
                }
            }
        } else if meters.is_recording {
            let idx = self.selected_track;
            if let Some(track) = self
                .tracks
                .get_mut(idx)
                .filter(|t| t.kind == TrackKind::Vocal)
            {
                let peak = meters.vocal_peak_l.max(meters.vocal_peak_r).clamp(0.02, 1.0);
                track.waveform.push(peak);
                if track.waveform.len() > 2048 {
                    track.waveform.remove(0);
                }
            }
        }

        // Handle OS drag & drop WAV files onto selected track
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        for path in dropped {
            self.load_wav_into_track(self.selected_track, path);
        }

        // Auto-collapse sidebar under 1024px
        if ctx.screen_rect().width() < 1024.0 {
            self.sidebar_open = false;
        }

        egui::TopBottomPanel::top("transport_bar")
            .frame(
                Frame::new()
                    .fill(theme::BG_PANEL)
                    .inner_margin(egui::Margin::symmetric(12, 8))
                    .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE)),
            )
            .show(ctx, |ui| {
                self.render_transport(ui, meters);
            });

        egui::TopBottomPanel::bottom("status_bar")
            .frame(
                Frame::new()
                    .fill(theme::BG_PANEL)
                    .inner_margin(egui::Margin::symmetric(12, 4))
                    .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(&self.status_line)
                            .small()
                            .color(theme::TEXT_SECONDARY),
                    );
                    if meters.recording_truncated {
                        ui.separator();
                        ui.label(
                            RichText::new("⚠ Recording truncated (buffer plin)")
                                .small()
                                .strong()
                                .color(theme::METER_HOT),
                        );
                    }
                    if !self.rack_open {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.small_button("▲ Show Rack / Mixer").clicked() {
                                self.rack_open = true;
                            }
                        });
                    }
                });
            });

        if self.rack_open {
            egui::TopBottomPanel::bottom("rack_dock")
                .resizable(true)
                .default_height(210.0)
                .min_height(150.0)
                .frame(
                    Frame::new()
                        .fill(theme::BG_PANEL)
                        .inner_margin(egui::Margin::same(10))
                        .stroke(Stroke::new(1.0_f32, theme::GLASS_RIM)),
                )
                .show(ctx, |ui| {
                    self.render_bottom_rack(ui, meters);
                });
        }

        if self.sidebar_open {
            let mut chosen_audio = None;
            let mut open = self.sidebar_open;
            egui::SidePanel::left("file_browser")
                .resizable(true)
                .default_width(250.0)
                .min_width(190.0)
                .max_width(320.0)
                .frame(
                    Frame::new()
                        .fill(theme::BG_PANEL)
                        .inner_margin(egui::Margin::same(10))
                        .stroke(Stroke::new(1.0_f32, theme::GLASS_RIM)),
                )
                .show(ctx, |ui| {
                    chosen_audio = self.browser.ui(ui, &mut open);
                });
            self.sidebar_open = open;
            if let Some(path) = chosen_audio {
                self.load_wav_into_track(self.selected_track, path);
            }
        }

        if self.ai_drawer_open {
            egui::SidePanel::right("ai_engineer_panel")
                .default_width(290.0)
                .min_width(250.0)
                .frame(
                    Frame::new()
                        .fill(theme::BG_PANEL)
                        .inner_margin(egui::Margin::same(12))
                        .stroke(Stroke::new(1.0_f32, theme::GLASS_RIM)),
                )
                .show(ctx, |ui| {
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        self.render_ai_panel(ui);
                    });
                });
        }

        egui::CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(theme::BG_CANVAS)
                    .inner_margin(egui::Margin::same(10)),
            )
            .show(ctx, |ui| {
                self.render_playlist(ui, meters);
            });

        self.render_plugin_popups(ctx);

        if meters.is_playing || meters.is_recording || self.ai_busy || meters_active {
            ctx.request_repaint_after(std::time::Duration::from_millis(16));
        }
    }
}

fn track_meter_peaks(meters: MeterSnapshot, idx: usize) -> (f32, f32) {
    let tid = TrackId(idx as u32);
    let count = (meters.track_count as usize).min(meters.tracks.len());
    if let Some(tm) = meters.tracks[..count].iter().find(|tm| tm.id == tid) {
        return (tm.peak_l, tm.peak_r);
    }
    match idx {
        0 => (meters.beat_peak_l, meters.beat_peak_r),
        1 => (meters.vocal_peak_l, meters.vocal_peak_r),
        _ => (0.0, 0.0),
    }
}

fn panel_frame() -> Frame {
    Frame::new()
        .fill(theme::BG_PANEL)
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin::same(10))
        .stroke(Stroke::new(1.0_f32, theme::GLASS_RIM))
}

fn paint_clip_block(
    painter: egui::Painter,
    lane_rect: Rect,
    clip: &UiClip,
    start_sec: f32,
    px_per_sec: f32,
    wave_color: Color32,
    is_dragging: bool,
) {
    let x0 = lane_rect.left() + start_sec * px_per_sec;
    let w = (clip.dur_sec * px_per_sec).max(8.0);
    let clip_rect = Rect::from_min_max(
        Pos2::new(x0, lane_rect.top() + 2.0),
        Pos2::new((x0 + w).min(lane_rect.right()), lane_rect.bottom() - 2.0),
    );
    if clip_rect.width() <= 1.0 {
        return;
    }
    let fill = if is_dragging {
        theme::METER_SAFE.gamma_multiply(0.22)
    } else {
        theme::ACCENT_LILAC.gamma_multiply(0.14)
    };
    let border = if is_dragging {
        theme::METER_SAFE
    } else {
        theme::ACCENT_LILAC.gamma_multiply(0.65)
    };
    painter.rect_filled(clip_rect, 4.0, fill);
    painter.rect_stroke(
        clip_rect,
        4.0,
        Stroke::new(1.0_f32, border),
        egui::StrokeKind::Inside,
    );
    let mid_y = clip_rect.center().y;
    let n = clip.peaks.len().max(1) as f32;
    for (i, &amp) in clip.peaks.iter().enumerate() {
        let x = x0 + (i as f32 / n) * w;
        if x < clip_rect.left() || x > clip_rect.right() - 1.0 {
            continue;
        }
        let h = amp.clamp(0.02, 1.0) * clip_rect.height() * 0.42;
        painter.line_segment(
            [Pos2::new(x, mid_y - h), Pos2::new(x, mid_y + h)],
            Stroke::new(1.5_f32, wave_color),
        );
    }
}

fn paint_timeline_lane(
    ui: &Ui,
    rect: Rect,
    track: &TrackView,
    _playhead_sec: f32,
    zoom: f32,
    is_recording_here: bool,
    dragging_clip_id: Option<u64>,
) {
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4.0, theme::BG_GLASS_DEEP);
    painter.rect_stroke(
        rect,
        4.0,
        Stroke::new(
            1.0_f32,
            if is_recording_here {
                theme::METER_HOT
            } else {
                theme::BORDER_SUBTLE
            },
        ),
        egui::StrokeKind::Inside,
    );

    let mid_y = rect.center().y;
    painter.line_segment(
        [Pos2::new(rect.left(), mid_y), Pos2::new(rect.right(), mid_y)],
        Stroke::new(1.0_f32, theme::BORDER_SUBTLE.gamma_multiply(0.5)),
    );

    let wave_color = if is_recording_here {
        theme::METER_HOT
    } else if track.enabled {
        theme::ACCENT_LILAC
    } else {
        theme::TEXT_SECONDARY
    };
    let px_per_sec = 48.0 * zoom;

    if !is_recording_here && !track.clips.is_empty() {
        for clip in &track.clips {
            if dragging_clip_id == Some(clip.id) {
                continue;
            }
            paint_clip_block(
                ui.painter_at(rect),
                rect,
                clip,
                clip.start_sec,
                px_per_sec,
                wave_color,
                false,
            );
        }
        return;
    }

    // Draw waveform if clip loaded or recording
    if !track.waveform.is_empty() {
        let clip_w = if track.clip_dur_sec > 0.0 {
            track.clip_dur_sec * px_per_sec
        } else {
            track.waveform.len() as f32 * (3.0 * zoom).clamp(1.5, 10.0)
        };
        let n = track.waveform.len().max(1) as f32;
        for (i, &amp) in track.waveform.iter().enumerate() {
            let x = rect.left() + (i as f32 / n) * clip_w;
            if x > rect.right() - 2.0 {
                break;
            }
            let h = amp.clamp(0.02, 1.0) * rect.height() * 0.44;
            painter.line_segment(
                [Pos2::new(x, mid_y - h), Pos2::new(x, mid_y + h)],
                Stroke::new(1.5_f32, wave_color),
            );
        }
    }
}

fn render_stereo_meter(ui: &mut Ui, peak_l: f32, peak_r: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(76.0, 28.0), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4.0, theme::BG_CANVAS);

    for (idx, level) in [peak_l, peak_r].into_iter().enumerate() {
        let clamped = level.clamp(0.0, 1.0);
        let y = rect.top() + 4.0 + idx as f32 * 11.0;
        let bar_bg = Rect::from_min_size(Pos2::new(rect.left() + 4.0, y), Vec2::new(68.0, 8.0));
        painter.rect_filled(bar_bg, 2.0, theme::BG_WIDGET);

        let fill_w = bar_bg.width() * clamped;
        let color = if clamped > 0.9 {
            theme::METER_HOT
        } else if clamped > 0.7 {
            theme::METER_WARN
        } else {
            theme::METER_SAFE
        };
        let bar_fg = Rect::from_min_size(bar_bg.min, Vec2::new(fill_w, 8.0));
        painter.rect_filled(bar_fg, 2.0, color);
    }
}

fn render_eq_curve(
    ui: &mut Ui,
    params: &mut VocalChainParams,
    selected_band: &mut usize,
    spectrum_history: &VecDeque<[f32; SPECTRUM_BINS]>,
) -> bool {
    let mut changed = false;
    let width = ui.available_width().max(260.0);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 115.0), Sense::click_and_drag());
    let painter = ui.painter_at(rect);

    painter.rect_filled(rect, 6.0, theme::BG_CANVAS);

    // Rolling spectrogram heatmap behind EQ curve (newest row at top)
    if !spectrum_history.is_empty() {
        let rows = spectrum_history.len();
        let row_h = (rect.height() / rows as f32).max(1.0);
        let bin_w = rect.width() / SPECTRUM_BINS as f32;
        for (r_idx, frame) in spectrum_history.iter().enumerate() {
            let y0 = rect.top() + r_idx as f32 * row_h;
            let age_fade = 1.0 - (r_idx as f32 / rows as f32) * 0.65;
            for (b_idx, &mag) in frame.iter().enumerate() {
                if mag < 0.03 {
                    continue;
                }
                let x0 = rect.left() + b_idx as f32 * bin_w;
                let base = if mag > 0.75 {
                    theme::METER_WARN
                } else if mag > 0.4 {
                    theme::METER_SAFE
                } else {
                    theme::ACCENT_LILAC
                };
                let alpha = (mag * 0.55 * age_fade).clamp(0.02, 0.55);
                painter.rect_filled(
                    Rect::from_min_size(Pos2::new(x0, y0), Vec2::new(bin_w + 0.5, row_h + 0.5)),
                    0.0,
                    base.gamma_multiply(alpha),
                );
            }
        }
    }

    painter.rect_stroke(
        rect,
        6.0,
        Stroke::new(1.0_f32, theme::BORDER_SUBTLE),
        egui::StrokeKind::Inside,
    );

    let mid_y = rect.center().y;
    // Subtle dB gridlines (-12, -6, +6, +12 dB)
    for db in [-12.0_f32, -6.0, 6.0, 12.0] {
        let gy = gain_to_y(db, rect);
        painter.line_segment(
            [Pos2::new(rect.left(), gy), Pos2::new(rect.right(), gy)],
            Stroke::new(0.5_f32, theme::BORDER_SUBTLE.gamma_multiply(0.45)),
        );
    }
    // Subtle frequency gridlines (100Hz, 1kHz, 10kHz)
    for (hz, label) in [(100.0_f32, "100"), (1_000.0, "1k"), (10_000.0, "10k")] {
        let gx = freq_to_x(hz, rect);
        painter.line_segment(
            [Pos2::new(gx, rect.top()), Pos2::new(gx, rect.bottom())],
            Stroke::new(0.5_f32, theme::BORDER_SUBTLE.gamma_multiply(0.45)),
        );
        painter.text(
            Pos2::new(gx + 3.0, rect.bottom() - 3.0),
            egui::Align2::LEFT_BOTTOM,
            label,
            egui::FontId::monospace(9.0),
            theme::TEXT_SECONDARY.gamma_multiply(0.6),
        );
    }
    painter.line_segment(
        [Pos2::new(rect.left(), mid_y), Pos2::new(rect.right(), mid_y)],
        Stroke::new(1.0_f32, theme::BORDER_SUBTLE),
    );

    let hpf_x = freq_to_x(params.hpf_hz, rect);
    painter.line_segment(
        [Pos2::new(hpf_x, rect.top()), Pos2::new(hpf_x, rect.bottom())],
        Stroke::new(1.0_f32, theme::METER_WARN.gamma_multiply(0.6)),
    );

    let steps = 80;
    let mut points = Vec::with_capacity(steps);
    for i in 0..steps {
        let frac = i as f32 / (steps - 1) as f32;
        let freq = 20.0 * (1000.0_f32).powf(frac);
        let mut gain_db = 0.0_f32;
        if freq < params.hpf_hz {
            let octaves = (params.hpf_hz / freq).log2();
            gain_db -= (octaves * 12.0).min(18.0);
        }
        for band in &params.eq_bands {
            if !band.enabled {
                continue;
            }
            let dist = (freq / band.freq_hz).log2() * band.q;
            gain_db += band.gain_db / (1.0 + dist * dist * 4.0);
        }
        let x = rect.left() + frac * rect.width();
        let y = gain_to_y(gain_db.clamp(-18.0, 18.0), rect);
        points.push(Pos2::new(x, y));
    }
    // Translucent lilac area fill under curve relative to 0 dB
    let mut fill_pts = Vec::with_capacity(points.len() + 2);
    fill_pts.push(Pos2::new(rect.left(), mid_y));
    fill_pts.extend_from_slice(&points);
    fill_pts.push(Pos2::new(rect.right(), mid_y));
    painter.add(Shape::convex_polygon(
        fill_pts,
        theme::ACCENT_LILAC.gamma_multiply(0.10),
        Stroke::NONE,
    ));
    painter.add(Shape::line(points, Stroke::new(2.0_f32, theme::ACCENT_LILAC)));

    // Selected band numeric readout badge in top-right corner
    if let Some(sb) = params.eq_bands.get(*selected_band) {
        let hz_str = if sb.freq_hz >= 1000.0 {
            format!("{:.2} kHz", sb.freq_hz / 1000.0)
        } else {
            format!("{:.0} Hz", sb.freq_hz)
        };
        painter.text(
            Pos2::new(rect.right() - 6.0, rect.top() + 5.0),
            egui::Align2::RIGHT_TOP,
            format!("B{} · {hz_str} · {:+.1} dB · Q {:.1}", *selected_band + 1, sb.gain_db, sb.q),
            egui::FontId::monospace(10.0),
            theme::TEXT_SECONDARY,
        );
    }

    if let Some(pointer) = response.interact_pointer_pos() {
        if response.clicked() || response.drag_started() {
            let mut best_idx = *selected_band;
            let mut best_dist = f32::MAX;
            for (idx, band) in params.eq_bands.iter().enumerate() {
                let pos = Pos2::new(freq_to_x(band.freq_hz, rect), gain_to_y(band.gain_db, rect));
                let dist = pos.distance(pointer);
                if dist < best_dist {
                    best_dist = dist;
                    best_idx = idx;
                }
            }
            if best_dist < 28.0 {
                *selected_band = best_idx;
            }
        }
        if response.dragged() {
            let band = &mut params.eq_bands[*selected_band];
            band.freq_hz = x_to_freq(pointer.x, rect);
            band.gain_db = y_to_gain(pointer.y, rect);
            changed = true;
        }
    }

    for (idx, band) in params.eq_bands.iter().enumerate() {
        let pos = Pos2::new(freq_to_x(band.freq_hz, rect), gain_to_y(band.gain_db, rect));
        let is_selected = idx == *selected_band;
        let fill = if !band.enabled {
            theme::TEXT_SECONDARY
        } else if is_selected {
            theme::ACCENT_LILAC
        } else {
            theme::BG_WIDGET
        };
        painter.circle(
            pos,
            if is_selected { 6.5 } else { 5.0 },
            fill,
            Stroke::new(1.5_f32, theme::ACCENT_LILAC),
        );
    }

    changed
}

fn sample_wav_preview(path: &PathBuf) -> (f32, Vec<f32>) {
    let Ok(bytes) = std::fs::read(path) else {
        return (0.0, Vec::new());
    };
    parse_wav_preview(&bytes)
}

fn parse_wav_preview(bytes: &[u8]) -> (f32, Vec<f32>) {
    if bytes.len() <= 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return (0.0, Vec::new());
    }
    let mut audio_format = 1u16;
    let mut channels = 1u16;
    let mut sample_rate = 0u32;
    let mut bits_per_sample = 16u16;
    let mut data_slice: Option<&[u8]> = None;

    let mut pos = 12usize;
    while pos + 8 <= bytes.len() {
        let id = &bytes[pos..pos + 4];
        let size = u32::from_le_bytes([
            bytes[pos + 4],
            bytes[pos + 5],
            bytes[pos + 6],
            bytes[pos + 7],
        ]) as usize;
        let body_start = pos + 8;
        let body_end = body_start.saturating_add(size).min(bytes.len());
        if id == b"fmt " && body_end >= body_start + 16 {
            audio_format = u16::from_le_bytes([bytes[body_start], bytes[body_start + 1]]);
            channels = u16::from_le_bytes([bytes[body_start + 2], bytes[body_start + 3]]).max(1);
            sample_rate = u32::from_le_bytes([
                bytes[body_start + 4],
                bytes[body_start + 5],
                bytes[body_start + 6],
                bytes[body_start + 7],
            ]);
            bits_per_sample = u16::from_le_bytes([bytes[body_start + 14], bytes[body_start + 15]]);
        } else if id == b"data" {
            data_slice = Some(&bytes[body_start..body_end]);
            break;
        }
        pos = body_end + (size & 1);
    }

    let Some(pcm) = data_slice else {
        return (0.0, Vec::new());
    };
    let bytes_per_sample = (bits_per_sample / 8) as usize;
    if sample_rate == 0 || bytes_per_sample == 0 || pcm.len() < bytes_per_sample {
        return (0.0, Vec::new());
    }
    let total_samples = pcm.len() / bytes_per_sample;
    let total_frames = total_samples / channels as usize;
    if total_frames == 0 {
        return (0.0, Vec::new());
    }
    let dur_sec = total_frames as f32 / sample_rate as f32;
    let bars = ((dur_sec * 16.0) as usize).clamp(64, 2048);
    let samples_per_bar = (total_samples / bars).max(1);
    let mut peaks = Vec::with_capacity(bars);
    for b in 0..bars {
        let s_start = b * samples_per_bar;
        if s_start >= total_samples {
            break;
        }
        let s_end = ((b + 1) * samples_per_bar).min(total_samples);
        let mut max_val = 0.0_f32;
        for s_idx in s_start..s_end {
            let o = s_idx * bytes_per_sample;
            let sample = match (audio_format, bits_per_sample) {
                (1, 16) => i16::from_le_bytes([pcm[o], pcm[o + 1]]) as f32 / 32768.0,
                (1, 24) => {
                    let v = ((pcm[o] as i32)
                        | ((pcm[o + 1] as i32) << 8)
                        | ((pcm[o + 2] as i8 as i32) << 16)) as f32;
                    v / 8_388_608.0
                }
                (1, 32) => {
                    i32::from_le_bytes([pcm[o], pcm[o + 1], pcm[o + 2], pcm[o + 3]]) as f32
                        / 2_147_483_648.0
                }
                (3, 32) => f32::from_le_bytes([pcm[o], pcm[o + 1], pcm[o + 2], pcm[o + 3]]),
                _ => 0.0,
            };
            max_val = max_val.max(sample.abs());
        }
        peaks.push(max_val.clamp(0.04, 1.0));
    }
    (dur_sec, peaks)
}

fn freq_to_x(freq_hz: f32, rect: Rect) -> f32 {
    let norm = (freq_hz.clamp(20.0, 20_000.0) / 20.0).log10() / 3.0;
    rect.left() + norm * rect.width()
}

fn x_to_freq(x: f32, rect: Rect) -> f32 {
    let norm = ((x - rect.left()) / rect.width()).clamp(0.0, 1.0);
    20.0 * 1000.0_f32.powf(norm)
}

fn gain_to_y(gain_db: f32, rect: Rect) -> f32 {
    let norm = 1.0 - ((gain_db.clamp(-18.0, 18.0) + 18.0) / 36.0);
    rect.top() + norm * rect.height()
}

fn y_to_gain(y: f32, rect: Rect) -> f32 {
    let norm = 1.0 - ((y - rect.top()) / rect.height()).clamp(0.0, 1.0);
    norm * 36.0 - 18.0
}

fn podcast_preset() -> VocalChainParams {
    let mut p = dsp::vocal();
    p.hpf_hz = 85.0;
    p.gate_thresh_db = -46.0;
    p.comp_thresh_db = -20.0;
    p.comp_ratio = 3.0;
    p.comp_makeup_db = 3.5;
    p.sat_drive = 0.08;
    p.sat_mix = 0.15;
    p.limiter_ceiling_db = -1.0;
    AiMixer::sanitize_params(&mut p);
    p
}

fn smooth_meter_val(prev: f32, target: f32) -> f32 {
    let target = target.clamp(0.0, 1.0);
    let next = if target >= prev {
        prev + (target - prev) * 0.65
    } else {
        prev * 0.84 + target * 0.16
    };
    if next < 0.001 {
        0.0
    } else {
        next
    }
}

fn format_bar_beat(playhead_sec: f32, bpm: f32) -> String {
    let beats_per_sec = (bpm.max(20.0)) / 60.0;
    let total_beats = (playhead_sec.max(0.0) * beats_per_sec).floor() as u32;
    let bar = total_beats / 4 + 1;
    let beat = total_beats % 4 + 1;
    let sub = ((playhead_sec.max(0.0) * beats_per_sec).fract() * 4.0).floor() as u32 + 1;
    format!("{bar:02}:{beat}.{sub}")
}

fn db_to_lin(db: f32) -> f32 {
    if db <= -90.0 {
        0.0
    } else {
        10.0_f32.powf(db / 20.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_wav(audio_format: u16, channels: u16, sample_rate: u32, bits: u16, data: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(44 + data.len());
        let byte_rate = sample_rate * channels as u32 * (bits as u32 / 8);
        let block_align = channels * (bits / 8);
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
        out.extend_from_slice(b"WAVE");
        out.extend_from_slice(b"fmt ");
        out.extend_from_slice(&16u32.to_le_bytes());
        out.extend_from_slice(&audio_format.to_le_bytes());
        out.extend_from_slice(&channels.to_le_bytes());
        out.extend_from_slice(&sample_rate.to_le_bytes());
        out.extend_from_slice(&byte_rate.to_le_bytes());
        out.extend_from_slice(&block_align.to_le_bytes());
        out.extend_from_slice(&bits.to_le_bytes());
        out.extend_from_slice(b"data");
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(data);
        out
    }

    #[test]
    fn wav_preview_short_header_returns_empty() {
        let (dur, peaks) = parse_wav_preview(&[0u8; 44]);
        assert_eq!(dur, 0.0);
        assert!(peaks.is_empty());
    }

    #[test]
    fn wav_preview_24bit_pcm() {
        // 48000 samples @ 48kHz mono = 1.0s, amplitude 0.5
        let val: i32 = 4_194_304; // 0.5 * 2^23
        let mut data = Vec::with_capacity(48000 * 3);
        for _ in 0..48000 {
            data.push((val & 0xFF) as u8);
            data.push(((val >> 8) & 0xFF) as u8);
            data.push(((val >> 16) & 0xFF) as u8);
        }
        let wav = make_wav(1, 1, 48000, 24, &data);
        let (dur, peaks) = parse_wav_preview(&wav);
        assert!((dur - 1.0).abs() < 0.01);
        assert!(!peaks.is_empty());
        assert!((peaks[0] - 0.5).abs() < 0.02);
    }

    #[test]
    fn wav_preview_32bit_float() {
        let mut data = Vec::with_capacity(48000 * 4);
        for _ in 0..48000 {
            data.extend_from_slice(&0.75_f32.to_le_bytes());
        }
        let wav = make_wav(3, 1, 48000, 32, &data);
        let (dur, peaks) = parse_wav_preview(&wav);
        assert!((dur - 1.0).abs() < 0.01);
        assert!(!peaks.is_empty());
        assert!((peaks[0] - 0.75).abs() < 0.02);
    }

    #[test]
    fn meter_smoothing_attacks_fast_and_releases_smoothly() {
        let risen = smooth_meter_val(0.0, 1.0);
        assert!(risen > 0.6);
        let decayed = smooth_meter_val(1.0, 0.0);
        assert!(decayed > 0.7 && decayed < 0.9);
    }

    #[test]
    fn bar_beat_formatting_matches_bpm() {
        assert_eq!(format_bar_beat(0.0, 120.0), "01:1.1");
        assert_eq!(format_bar_beat(2.0, 120.0), "02:1.1");
    }

    struct SpyEngine {
        sent: Vec<EngineCommand>,
        last_analysis_track: Option<TrackId>,
    }

    impl SpyEngine {
        fn new() -> Self {
            Self {
                sent: Vec::new(),
                last_analysis_track: None,
            }
        }
    }

    impl EngineBridge for SpyEngine {
        fn send(&mut self, cmd: EngineCommand) -> Result<(), String> {
            self.sent.push(cmd);
            Ok(())
        }
        fn meters(&mut self) -> MeterSnapshot {
            MeterSnapshot::default()
        }
        fn analysis_input(&mut self, track: TrackId) -> Result<(u32, Vec<f32>), String> {
            self.last_analysis_track = Some(track);
            Err("spy-stop".to_owned())
        }
    }

    #[test]
    fn plugin_popup_keys_isolate_tracks() {
        let mut app = OxideApp::new(Box::new(SpyEngine::new()));
        app.open_plugin_popup(TrackId(0), ChainDevice::Eq);
        app.open_plugin_popup(TrackId(1), ChainDevice::Eq);
        assert_eq!(app.open_plugin_windows.len(), 2);
        assert!(app.open_plugin_windows.contains(&(TrackId(0), ChainDevice::Eq)));
        assert!(app.open_plugin_windows.contains(&(TrackId(1), ChainDevice::Eq)));
    }

    #[test]
    fn trigger_ai_mix_passes_selected_track_id() {
        let spy = SpyEngine::new();
        let mut app = OxideApp::new(Box::new(spy));
        app.tracks.push(TrackView::new(3, "Track 3 (Lead)"));
        app.selected_track = 2;
        app.trigger_ai_mix();
        assert!(app.status_line.contains("spy-stop"));
    }

    #[test]
    fn poll_ai_result_applies_to_original_target_track_after_selection_change() {
        let mut app = OxideApp::new(Box::new(SpyEngine::new()));
        app.tracks.push(TrackView::new(3, "Track 3 (Lead)"));
        let original_track_0_params = app.tracks[0].params;
        let original_track_2_params = app.tracks[2].params;

        let mut suggested = podcast_preset();
        AiMixer::sanitize_params(&mut suggested);
        assert_ne!(suggested, original_track_2_params);

        let (tx, rx) = mpsc::channel();
        app.ai_busy = true;
        app.ai_rx = Some(rx);
        app.selected_track = 0; // utilizatorul schimbă selecția în timpul cererii AI pentru pista 2

        tx.send((
            2,
            Ok(AiEngineerResponse {
                suggested_params: suggested,
                explanation: "test".to_owned(),
            }),
        ))
        .unwrap();

        app.poll_ai_result();

        assert!(!app.ai_busy);
        assert_eq!(app.tracks[2].params, suggested);
        assert_eq!(app.tracks[0].params, original_track_0_params);
    }

    #[test]
    fn toggle_record_requires_vocal_track() {
        let mut app = OxideApp::new(Box::new(SpyEngine::new()));
        app.selected_track = 0; // Beat (Audio)
        app.toggle_record(false);
        assert!(app.status_line.contains("VOC"));

        app.selected_track = 1; // Vocal
        app.toggle_record(false);
        assert!(app.status_line.contains("Înregistrare activă"));
    }

    #[test]
    fn podcast_preset_is_within_safe_bounds() {
        let p = podcast_preset();
        let mut clamped = p;
        AiMixer::sanitize_params(&mut clamped);
        assert_eq!(p, clamped);
    }

    #[test]
    fn set_track_send_clamps_values() {
        let mut app = OxideApp::new(Box::new(SpyEngine::new()));
        app.set_track_send(1, AuxBus::Reverb, 1.5);
        app.set_track_send(1, AuxBus::Delay, -0.2);
        assert_eq!(app.tracks[1].reverb_send, 1.0);
        assert_eq!(app.tracks[1].delay_send, 0.0);
    }

    #[test]
    fn split_clip_at_playhead_creates_two_adjacent_clips() {
        let mut app = OxideApp::new(Box::new(SpyEngine::new()));
        app.selected_track = 0;
        app.tracks[0].clips.push(UiClip {
            id: 42,
            start_sec: 1.0,
            dur_sec: 4.0,
            peaks: vec![0.2, 0.4, 0.6, 0.8],
            name: "beat.mp3".to_owned(),
        });
        assert!(app.split_clip_at_playhead(3.0));
        assert_eq!(app.tracks[0].clips.len(), 2);
        assert!((app.tracks[0].clips[0].start_sec - 1.0).abs() < 1e-4);
        assert!((app.tracks[0].clips[0].dur_sec - 2.0).abs() < 1e-4);
        assert!((app.tracks[0].clips[1].start_sec - 3.0).abs() < 1e-4);
        assert!((app.tracks[0].clips[1].dur_sec - 2.0).abs() < 1e-4);
        assert_ne!(app.tracks[0].clips[0].id, app.tracks[0].clips[1].id);
    }

    #[test]
    fn move_clip_transfers_between_tracks_and_updates_start_sec() {
        let mut app = OxideApp::new(Box::new(SpyEngine::new()));
        app.tracks[0].clips.push(UiClip {
            id: 7,
            start_sec: 0.0,
            dur_sec: 3.0,
            peaks: vec![0.5; 4],
            name: "clip.mp3".to_owned(),
        });
        assert!(app.move_clip_to_track(7, 0, 1, 5.5));
        assert!(app.tracks[0].clips.is_empty());
        assert_eq!(app.tracks[1].clips.len(), 1);
        assert_eq!(app.tracks[1].clips[0].id, 7);
        assert!((app.tracks[1].clips[0].start_sec - 5.5).abs() < 1e-4);
    }
}
