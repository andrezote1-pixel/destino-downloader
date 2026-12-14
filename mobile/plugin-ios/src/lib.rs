//! The iPhone side of Destino: keeps downloading in the background and with the screen
//! locked, and shows the progress on the lock screen (Live Activity, Dynamic Island and
//! widgets). Swift code in `ios/`.

use serde::Serialize;
use tauri::plugin::{Builder, TauriPlugin};
#[cfg(target_os = "ios")]
use tauri::Manager;
use tauri::{AppHandle, Runtime};

#[cfg(target_os = "ios")]
tauri::ios_plugin_binding!(init_plugin_destino_ios);

/// What the lock screen shows.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// Downloads running now.
    pub active: u32,
    /// Waiting or paused.
    pub waiting: u32,
    /// Finished (still in the list).
    pub done: u32,
    /// Bytes per second, all downloads.
    pub speed: f64,
    /// 0…1, of what is running (bytes done ÷ bytes known).
    pub progress: f64,
    /// Name of the first running download.
    pub name: String,
    /// Seconds left for everything running, when known.
    pub eta: Option<u64>,
    /// The last download that finished (shown when nothing else is running).
    pub last_done: Option<String>,
}

#[cfg(target_os = "ios")]
struct Native<R: Runtime>(tauri::plugin::PluginHandle<R>);

pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("destino-ios")
        .setup(|_app, _api| {
            #[cfg(target_os = "ios")]
            {
                let handle = _api.register_ios_plugin(init_plugin_destino_ios)?;
                _app.manage(Native(handle));
            }
            Ok(())
        })
        .build()
}

/// Sends the status to iOS: keeps the app awake while something downloads and updates the
/// lock screen. Does nothing on other systems.
pub fn set_status<R: Runtime>(app: &AppHandle<R>, status: &Status) {
    #[cfg(target_os = "ios")]
    if let Some(native) = app.try_state::<Native<R>>() {
        if let Err(e) = native.0.run_mobile_plugin::<()>("setStatus", status) {
            eprintln!("destino-ios: {e}");
        }
    }
    #[cfg(not(target_os = "ios"))]
    let _ = (app, status);
}
