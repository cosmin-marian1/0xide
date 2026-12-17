use std::{fs, path::PathBuf};

use tauri::{AppHandle, Manager, State};

use crate::{commands, engine_state::EngineState};

fn path(app: &AppHandle) -> Result<PathBuf, String> {
    app.path()
        .app_local_data_dir()
        .map(|dir| dir.join("recovery").join("session.0x"))
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn recovery_available(app: AppHandle) -> Result<bool, String> {
    path(&app)?.try_exists().map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn write_recovery(app: AppHandle, state: State<'_, EngineState>) -> Result<(), String> {
    let path = path(&app)?;
    commands::autosave_project(state, path).await
}

#[tauri::command]
pub async fn restore_recovery(app: AppHandle, state: State<'_, EngineState>) -> Result<(), String> {
    commands::load_project(state, path(&app)?).await
}

#[tauri::command]
pub fn dismiss_recovery(app: AppHandle) -> Result<(), String> {
    match fs::remove_file(path(&app)?) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.to_string()),
    }
}
