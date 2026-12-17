use std::{
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
};

use serde_json::{json, Value};
use tauri::ipc::Response;

fn audio_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            extension.eq_ignore_ascii_case("wav") || extension.eq_ignore_ascii_case("mp3")
        })
}

#[tauri::command]
pub async fn list_audio_files(directory: PathBuf) -> Result<Vec<Value>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let entries = fs::read_dir(directory).map_err(|error| error.to_string())?;
        let mut files: Vec<_> = entries
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| audio_extension(path) && path.is_file())
            .collect();
        files.sort();
        Ok(files
            .into_iter()
            .filter_map(|path| {
                let name = path.file_name()?.to_str()?;
                Some(json!({ "name": name, "path": path.to_str()? }))
            })
            .collect())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn preview_audio(path: PathBuf) -> Result<Response, String> {
    tauri::async_runtime::spawn_blocking(move || {
        const MAX_BYTES: u64 = 32 * 1024 * 1024;
        if !audio_extension(&path) || !path.is_file() {
            return Err("Select a WAV or MP3 audio file".to_owned());
        }
        let file = File::open(path).map_err(|error| error.to_string())?;
        let mut data = Vec::new();
        file.take(MAX_BYTES + 1)
            .read_to_end(&mut data)
            .map_err(|error| error.to_string())?;
        if data.len() as u64 > MAX_BYTES {
            return Err("Audio preview is limited to 32 MiB".to_owned());
        }
        Ok(Response::new(data))
    })
    .await
    .map_err(|error| error.to_string())?
}
