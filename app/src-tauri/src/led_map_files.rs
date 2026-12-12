//! LED maps saved to and loaded from files, to keep them or to send them. Only this module opens the system's file
//! dialogs and touches the chosen file: the interface gets no access to files.

use perihub_core::ledmap::{LedMap, MAX_BYTES};
use tauri::AppHandle;
use tauri_plugin_dialog::{DialogExt, FilePath};

async fn ask(app: AppHandle, save_as: Option<String>) -> Result<Option<std::path::PathBuf>, String> {
    let picked = tauri::async_runtime::spawn_blocking(move || {
        let dialog = app.dialog().file().add_filter("PeriHub LED map", &["json"]);
        match save_as {
            Some(name) => dialog.set_title("Export LED map").set_file_name(name).blocking_save_file(),
            None => dialog.set_title("Import LED map").blocking_pick_file(),
        }
    })
    .await
    .map_err(|e| e.to_string())?;
    picked.map(FilePath::into_path).transpose().map_err(|e| e.to_string())
}

/// Saves a map to a file the user chooses, checked first. Returns `false` if the dialog was cancelled.
#[tauri::command]
pub async fn led_map_export(app: AppHandle, map: LedMap) -> Result<bool, String> {
    map.validate()?;
    let Some(path) = ask(app, Some(format!("{}.json", map.id))).await? else { return Ok(false) };
    std::fs::write(&path, map.to_json()).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    Ok(true)
}

/// Reads a map from a file the user chooses, checked. `None` if the dialog was cancelled.
#[tauri::command]
pub async fn led_map_import(app: AppHandle) -> Result<Option<LedMap>, String> {
    let Some(path) = ask(app, None).await? else { return Ok(None) };
    let size = std::fs::metadata(&path).map_err(|e| e.to_string())?.len();
    if size > MAX_BYTES as u64 {
        return Err("this file is too big to be an LED map".into());
    }
    let text = std::fs::read_to_string(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    LedMap::parse(&text).map(Some)
}
