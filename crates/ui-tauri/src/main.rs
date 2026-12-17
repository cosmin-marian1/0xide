#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod browser;
mod commands;
mod engine_state;
mod recovery;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    tauri::Builder::default()
        .manage(engine_state::EngineState::start()?)
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            commands::send_command,
            commands::meters,
            commands::live_waveform,
            commands::live_spectrum,
            commands::eq_response,
            commands::clip_waveform,
            commands::track_clips,
            commands::plugin_catalog,
            commands::plugin_meters,
            commands::project_snapshot,
            commands::analysis_input,
            commands::analyze_track,
            commands::ai_mix,
            commands::ai_mix_full,
            commands::ai_chat,
            commands::subscribe_telemetry,
            commands::acknowledge_telemetry,
            commands::unsubscribe_telemetry,
            commands::save_project,
            commands::load_project,
            commands::autosave_project,
            commands::open_plugin_window,
            browser::list_audio_files,
            browser::preview_audio,
            recovery::recovery_available,
            recovery::write_recovery,
            recovery::restore_recovery,
            recovery::dismiss_recovery,
        ])
        .run(tauri::generate_context!())?;
    Ok(())
}
