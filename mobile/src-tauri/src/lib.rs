//! Destino Downloader for iPhone: the same engine as the computer (links, Google Drive,
//! MediaFire, Mega…, torrents), files saved in the app's folder (visible in Files), and links
//! sent to the computer from anywhere.

use prism_core::manager::{Core, CoreOptions};
use std::collections::HashSet;
use std::time::Duration;

use tauri::{AppHandle, Manager, State};
use tauri_plugin_destino_ios::Status;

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

/// The lock-screen summary of the list.
fn status_of(items: &[serde_json::Value], last_done: Option<String>) -> Status {
    let mut s = Status { last_done, ..Status::default() };
    let (mut got, mut total, mut eta) = (0u64, 0u64, None::<u64>);
    for i in items {
        let flag = |k: &str| i[k].as_bool().unwrap_or(false);
        if flag("active") {
            s.active += 1;
            if s.name.is_empty() {
                s.name = i["name"].as_str().unwrap_or_default().to_string();
            }
            s.speed += i["speed"].as_f64().unwrap_or(0.0);
            if let Some(size) = i["size"].as_u64().filter(|n| *n > 0) {
                got += i["downloaded"].as_u64().unwrap_or(0).min(size);
                total += size;
            }
            if let Some(e) = i["eta"].as_u64() {
                eta = Some(eta.map_or(e, |m: u64| m.max(e)));
            }
        } else if flag("done") {
            s.done += 1;
        } else if !i["error"].is_string() {
            s.waiting += 1;
        }
    }
    if total > 0 {
        s.progress = got as f64 / total as f64;
    }
    s.eta = eta;
    s
}

/// Keeps the lock screen (and the background sound) in step with the downloads.
fn watch_status(app: AppHandle) {
    std::thread::spawn(move || {
        let core = app.state::<Core>().inner().clone();
        let done_of = |items: &[serde_json::Value]| -> HashSet<String> {
            items
                .iter()
                .filter(|i| i["done"].as_bool().unwrap_or(false))
                .filter_map(|i| i["id"].as_str().map(str::to_string))
                .collect()
        };
        let mut seen = done_of(&core.phone_items());
        let mut last_done: Option<String> = None;
        let mut sent: Option<Status> = None;
        loop {
            let items = core.phone_items();
            for i in &items {
                if i["done"].as_bool().unwrap_or(false) {
                    if let Some(id) = i["id"].as_str() {
                        if seen.insert(id.to_string()) {
                            last_done = i["name"].as_str().map(str::to_string);
                        }
                    }
                }
            }
            let status = status_of(&items, last_done.clone());
            if status.active > 0 || sent.as_ref() != Some(&status) {
                tauri_plugin_destino_ios::set_status(&app, &status);
                sent = Some(status);
            }
            std::thread::sleep(Duration::from_secs(2));
        }
    });
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_destino_ios::init())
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
            watch_status(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![snapshot, add_link, pause, resume, remove, downloads_dir])
        .run(tauri::generate_context!())
        .expect("Destino");
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn lock_screen_summary() {
        let items = vec![
            json!({"id":"a","name":"um.zip","active":true,"done":false,"downloaded":50,"size":100,"speed":10,"eta":5}),
            json!({"id":"b","name":"dois.iso","active":true,"done":false,"downloaded":150,"size":300,"speed":20,"eta":15}),
            json!({"id":"c","name":"tres","active":false,"done":false,"paused":true,"downloaded":0,"size":null,"speed":0,"eta":null,"error":null}),
            json!({"id":"d","name":"quatro","active":false,"done":true}),
            json!({"id":"e","name":"falhou","active":false,"done":false,"error":"x"}),
        ];
        let s = status_of(&items, Some("quatro".into()));
        assert_eq!((s.active, s.waiting, s.done), (2, 1, 1));
        assert_eq!(s.name, "um.zip");
        assert!((s.progress - 0.5).abs() < 1e-9);
        assert_eq!(s.speed, 30.0);
        assert_eq!(s.eta, Some(15));
        assert_eq!(s.last_done.as_deref(), Some("quatro"));
        assert_eq!(status_of(&[], None), Status::default());
    }

    #[test]
    fn swift_shared_file_is_the_same_in_app_and_widget() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let a = std::fs::read_to_string(dir.join("plugin-ios/ios/Sources/DestinoShared.swift")).unwrap();
        let b = std::fs::read_to_string(dir.join("ios-widget/Sources/DestinoShared.swift")).unwrap();
        assert_eq!(a, b, "DestinoShared.swift must be equal in plugin-ios and ios-widget");
    }
}
