//! Destino Downloader for iPhone: the same engine as the computer (links, Google Drive,
//! MediaFire, Mega…, torrents), files saved in the app's folder (visible in Files), and links
//! sent to the computer from anywhere.

use prism_core::manager::{Core, CoreOptions};
use tauri::{Manager, State};

type CmdResult<T> = Result<T, String>;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// The downloads, with live progress.
#[tauri::command]
fn snapshot(core: State<'_, Core>) -> serde_json::Value {
    serde_json::json!({ "items": core.phone_items() })
}

/// Downloads a link here on the iPhone (best choices, every file of a folder or torrent).
#[tauri::command]
async fn add_link(core: State<'_, Core>, url: String) -> CmdResult<String> {
    if Core::link_needs_computer(&url) {
        return Err("Vídeos do YouTube, Instagram e afins são baixados pelo computador: escolha “No PC”.".into());
    }
    core.phone_add(&url).await.map_err(err)
}

#[tauri::command]
fn pause(core: State<'_, Core>, id: String) {
    core.pause_items(&[id]);
}

#[tauri::command]
fn resume(core: State<'_, Core>, id: String) {
    core.start_items(&[id]);
}

/// Removes from the list; `delete_file` also deletes the file.
#[tauri::command]
async fn remove(core: State<'_, Core>, id: String, delete_file: bool) -> CmdResult<()> {
    core.delete_items(&[id], delete_file, true).await.map_err(err)
}

/// The folder the files go to (opened in the Files app).
#[tauri::command]
fn downloads_dir(core: State<'_, Core>) -> String {
    core.settings().downloads.default_dir.to_string_lossy().into_owned()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let data = app.path().app_data_dir()?;
            // iPhone: the app's Documents folder, which the Files app shows ("On My iPhone ›
            // Destino").
            let downloads = app.path().document_dir().unwrap_or_else(|_| data.join("Downloads"));
            std::fs::create_dir_all(&downloads)?;
            let core = tauri::async_runtime::block_on(Core::start(CoreOptions {
                data_dir: data,
                ipc: false,
                clipboard: false,
            }))?;
            core.update_settings(&serde_json::json!({
                "downloads": {"defaultDir": downloads, "folderPerFile": false, "useCategoryFolders": false},
                "sounds": {"enabled": false},
                "subtitles": {"films": false},
            }))?;
            app.manage(core);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![snapshot, add_link, pause, resume, remove, downloads_dir])
        .run(tauri::generate_context!())
        .expect("Destino");
}
