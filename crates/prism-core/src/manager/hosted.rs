//! Destino: opening links to file-sharing sites (see [`crate::hosters`]).

use super::Core;
use super::capture::NewItem;
use crate::events::CaptureSource;
use crate::events::{BatchEntry, CoreEvent};
use crate::hosters::{self, Link};

impl Core {
    /// A link to a file-sharing page: the file behind it opens the download window, a shared
    /// folder opens the list of its files.
    pub(crate) fn open_hosted(&self, link: Link, n: NewItem, source: CaptureSource) {
        let core = self.clone();
        tokio::spawn(async move {
            let site = hosters::site_name(&link);
            match hosters::resolve(&link).await {
                Ok(r) if r.files.len() == 1 && r.title.is_none() => {
                    let f = r.files.into_iter().next().unwrap_or_default();
                    let page = n.url.clone();
                    let item = NewItem {
                        url: f.url,
                        file_name: f.name.map(|x| super::sanitize_name(&x)).or(n.file_name.clone()),
                        size: f.size.or(n.size),
                        referer: Some(page),
                        mega: f.mega_key,
                        ..n
                    };
                    core.capture(item, source);
                }
                Ok(r) => {
                    let title = r.title.unwrap_or_else(|| format!("Pasta do {site}"));
                    let entries = r.files.into_iter().map(entry_of).collect();
                    core.open_batch(title, Some(n.url.clone()), entries);
                }
                Err(e) => {
                    tracing::warn!(url = %n.url, "{site}: {e:#}");
                    // A private Drive file opens only with the user's sign-in: its page goes to
                    // the browser, where "Download" hands the file to Destino (with the sign-in).
                    if let Link::DriveFile(id) = &link
                        && source != CaptureSource::Browser
                        && format!("{e:#}").contains("privado")
                    {
                        open_in_browser(&format!("https://drive.google.com/file/d/{id}/view"));
                    }
                    core.emit(CoreEvent::Notify {
                        title: format!("Não deu para abrir o link do {site}"),
                        body: format!("{e:#}"),
                    });
                }
            }
        });
    }

    /// The batch's links to file-sharing pages, replaced by their files.
    pub(crate) async fn expand_hosted(&self, entries: Vec<BatchEntry>) -> Vec<BatchEntry> {
        let mut out = Vec::new();
        for e in entries {
            let Some(link) = hosters::detect(&e.url).filter(|_| e.mega.is_none()) else {
                out.push(e);
                continue;
            };
            match hosters::resolve(&link).await {
                Ok(r) => out.extend(r.files.into_iter().map(|f| BatchEntry { referer: Some(e.url.clone()), ..entry_of(f) })),
                Err(err) => {
                    tracing::warn!(url = %e.url, "{}: {err:#}", hosters::site_name(&link));
                    out.push(e);
                }
            }
        }
        out
    }

    /// Mega files arrive encrypted: decrypted here, once, before anything else looks at them.
    pub(crate) async fn decrypt_mega(&self, id: &str) {
        let Some(item) = self.item(id) else { return };
        let Some(key) = item.extra.mega.clone() else { return };
        let path = item.path();
        let result = tokio::task::spawn_blocking(move || hosters::mega_decrypt_file(&path, &key)).await;
        let error = match result {
            Ok(Ok(())) => {
                self.with_item(id, |i| i.extra.mega = None);
                return;
            }
            Ok(Err(e)) => format!("{e:#}"),
            Err(e) => e.to_string(),
        };
        tracing::error!(item = %id, "Mega: could not decrypt: {error}");
        self.emit(CoreEvent::Notify {
            title: "Arquivo do Mega".into(),
            body: format!("{}: não foi possível abrir o arquivo ({error})", item.file_name),
        });
    }
}

fn entry_of(f: hosters::Found) -> BatchEntry {
    BatchEntry {
        url: f.url,
        file_name: f.name.map(|n| n.replace('/', " - ")).unwrap_or_default(),
        size: f.size,
        mega: f.mega_key,
        ..Default::default()
    }
}

/// Opens an address in the default browser.
fn open_in_browser(url: &str) {
    #[cfg(windows)]
    let r = {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", url])
            .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
            .spawn()
    };
    #[cfg(target_os = "macos")]
    let r = std::process::Command::new("open").arg(url).spawn();
    #[cfg(target_os = "linux")]
    let r = std::process::Command::new("xdg-open").arg(url).spawn();
    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    let r: std::io::Result<()> = Ok(());
    if let Err(e) = r {
        tracing::warn!("could not open the browser: {e}");
    }
}
