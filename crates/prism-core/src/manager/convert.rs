//! Destino: converting finished downloads (the format picked in the download window, or
//! "Convert to…" later) and handing books to the iPad over the home Wi-Fi.

use std::collections::HashMap;
use std::path::PathBuf;

use anyhow::{Context, Result, anyhow, bail};
use parking_lot::Mutex;

use super::Core;
use crate::convert::{self, Converter};
use crate::events::CoreEvent;
use crate::model::{ConvertState, DownloadItem, Status};

/// One conversion at a time: Word and Excel are heavy, and a second one would wait anyway.
static ONE_AT_A_TIME: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Port the iPad reaches the computer on (another one if it's taken).
const SHARE_PORT: u16 = 47811;

#[derive(Default)]
pub(crate) struct ShareState {
    /// Book links: token → item id.
    links: Mutex<HashMap<String, String>>,
    /// Port of the server the iPad downloads from (on the local network).
    server: tokio::sync::OnceCell<u16>,
    /// The phone's relay listener is running (one per program).
    pub(crate) relay_running: std::sync::atomic::AtomicBool,
}

/// What the "Send to the iPad" window shows.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShareLink {
    pub url: String,
    /// The QR code of `url`, as an SVG image.
    pub qr_svg: String,
    pub file_name: String,
    pub size: Option<u64>,
}

impl Core {
    /// After a download: converts it when the download window asked for it. Returns whether it
    /// started (the rest of the finishing steps follow the conversion).
    pub(crate) fn convert_later(&self, item: &DownloadItem) -> bool {
        let Some(c) = item.extra.convert.clone() else {
            return false;
        };
        if c.state != "waiting" {
            return false;
        }
        self.spawn_conversion(item.id.clone(), true);
        true
    }

    /// "Convert to…" on a finished download (only the converted file stays).
    pub fn convert_item(&self, id: &str, to: &str, ipad: bool) -> Result<()> {
        let item = self.item(id).context("download não encontrado")?;
        if item.status != Status::Completed {
            bail!("o download ainda não terminou");
        }
        if matches!(item.extra.convert.as_ref().map(|c| c.state.as_str()), Some("running")) {
            bail!("já está convertendo");
        }
        let from = convert::extension(&item.file_name);
        if from != to.to_ascii_lowercase() {
            convert::plan(&from, to)?;
        }
        self.with_item(id, |i| {
            i.extra.convert = Some(ConvertState {
                to: to.to_ascii_lowercase(),
                ipad,
                state: "waiting".into(),
                ..Default::default()
            })
        });
        self.spawn_conversion(id.to_string(), false);
        Ok(())
    }

    fn spawn_conversion(&self, id: String, then_finish: bool) {
        let core = self.clone();
        tokio::spawn(async move {
            let result = core.run_conversion(&id).await;
            let ipad = core.item(&id).and_then(|i| i.extra.convert).is_some_and(|c| c.ipad);
            match result {
                Ok(()) => {
                    if ipad {
                        core.emit(CoreEvent::ShareBook { id: id.clone() });
                    }
                }
                Err(e) => {
                    tracing::warn!(item = %id, "conversion failed: {e:#}");
                    let name = core.item(&id).map(|i| i.file_name).unwrap_or_default();
                    core.with_item(&id, |i| {
                        if let Some(c) = i.extra.convert.as_mut() {
                            c.state = "failed".into();
                            c.error = Some(format!("{e:#}"));
                        }
                    });
                    core.emit(CoreEvent::Notify {
                        title: "Não foi possível converter".into(),
                        body: format!("{name}: {e:#}. O arquivo baixado continua na pasta."),
                    });
                }
            }
            if then_finish && let Some(item) = core.item(&id) {
                core.finish_steps(&item);
            }
        });
    }

    async fn run_conversion(&self, id: &str) -> Result<()> {
        let item = self.item(id).context("download não encontrado")?;
        let c = item.extra.convert.clone().context("nada a converter")?;
        let input = item.path();
        if !input.is_file() {
            bail!("o arquivo não está mais na pasta");
        }
        let from = convert::extension(&item.file_name);
        if from == c.to {
            // Already in that format (an EPUB for the iPad): nothing to convert.
            self.with_item(id, |i| {
                if let Some(c) = i.extra.convert.as_mut() {
                    c.state = "done".into();
                }
            });
            return Ok(());
        }
        let _turn = ONE_AT_A_TIME.lock().await;
        self.touch_conversion(id, "running");
        tracing::info!(file = %input.display(), to = %c.to, "converting the download");
        let converter = Converter::new(self.0.data_dir.join("tools"));
        let output = converter.convert(&input, &c.to).await?;
        // Only the converted file stays.
        if let Err(e) = std::fs::remove_file(&input) {
            tracing::warn!("could not remove the downloaded file after converting: {e}");
        }
        let size = std::fs::metadata(&output).map(|m| m.len()).ok();
        let new_name = output.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        tracing::info!(file = %output.display(), "converted");
        self.with_item(id, |i| {
            let old = std::mem::replace(&mut i.file_name, new_name.clone());
            if let Some(s) = size {
                i.size = Some(s);
                i.downloaded = s;
            }
            if let Some(c) = i.extra.convert.as_mut() {
                c.state = "done".into();
                c.error = None;
                c.original = Some(old);
            }
        });
        Ok(())
    }

    fn touch_conversion(&self, id: &str, state: &str) {
        self.with_item(id, |i| {
            if let Some(c) = i.extra.convert.as_mut() {
                c.state = state.into();
                c.error = None;
            }
        });
    }

    // ----- the iPad ----------------------------------------------------------------------

    /// A link (and its QR code) the iPad opens on the same Wi-Fi to put the book in Books.
    pub async fn share_book(&self, id: &str) -> Result<ShareLink> {
        let item = self.item(id).context("download não encontrado")?;
        let path = item.path();
        if item.status != Status::Completed || !path.is_file() {
            bail!("o arquivo ainda não está pronto");
        }
        let ip = lan_ip().context("o computador não está conectado a uma rede (Wi-Fi ou cabo)")?;
        let port = self.share_server().await?;
        let token = {
            let mut links = self.0.share.links.lock();
            match links.iter().find(|(_, v)| *v == id) {
                Some((t, _)) => t.clone(),
                None => {
                    let t = random_token();
                    links.insert(t.clone(), id.to_string());
                    t
                }
            }
        };
        let url = format!("http://{ip}:{port}/l/{token}");
        Ok(ShareLink {
            qr_svg: qr_svg(&url)?,
            url,
            file_name: item.file_name.clone(),
            size: item.size,
        })
    }

    pub(crate) async fn share_server(&self) -> Result<u16> {
        let core = self.clone();
        let port = self
            .0
            .share
            .server
            .get_or_try_init(|| async move {
                let any = std::net::Ipv4Addr::UNSPECIFIED;
                let listener = match tokio::net::TcpListener::bind((any, SHARE_PORT)).await {
                    Ok(l) => l,
                    Err(_) => tokio::net::TcpListener::bind((any, 0)).await?,
                };
                let port = listener.local_addr()?.port();
                let app = axum::Router::new()
                    .route("/l/{token}", axum::routing::get(share_page))
                    .route("/l/{token}/{*name}", axum::routing::get(share_file))
                    .merge(super::phone::routes())
                    .with_state(core);
                tokio::spawn(async move {
                    if let Err(e) = axum::serve(listener, app).await {
                        tracing::error!("book server stopped: {e}");
                    }
                });
                anyhow::Ok(port)
            })
            .await?;
        Ok(*port)
    }
}

fn shared_item(core: &Core, token: &str) -> Option<(DownloadItem, PathBuf)> {
    let id = core.0.share.links.lock().get(token).cloned()?;
    let item = core.item(&id)?;
    let path = item.path();
    path.is_file().then_some((item, path))
}

/// The page the QR code opens: the book's name and a big button.
async fn share_page(
    axum::extract::State(core): axum::extract::State<Core>,
    axum::extract::Path(token): axum::extract::Path<String>,
) -> axum::response::Response {
    use axum::response::IntoResponse;
    let Some((item, _)) = shared_item(&core, &token) else {
        return (axum::http::StatusCode::NOT_FOUND, axum::response::Html(page("Link expirado", "<p>Abra de novo o QR code no Destino Downloader.</p>"))).into_response();
    };
    let name = html_escape(&item.file_name);
    let href = format!(
        "/l/{token}/{}",
        percent_encoding::utf8_percent_encode(&item.file_name, percent_encoding::NON_ALPHANUMERIC)
    );
    let is_book = convert::extension(&item.file_name) == "epub";
    let hint = if is_book {
        "Toque no botão. Se o iPad perguntar, escolha <b>Abrir em Livros</b> — o livro fica salvo no app."
    } else {
        "Toque no botão, depois em <b>Compartilhar</b> (o quadrado com a seta) e escolha <b>Livros</b>."
    };
    let body = format!(
        "<div class=\"book\">📖</div><h1>{name}</h1><p class=\"size\">{}</p><a class=\"btn\" href=\"{href}\">Abrir no app Livros</a><p>{hint}</p>",
        item.size.map(human_size).unwrap_or_default()
    );
    axum::response::Html(page(&item.file_name, &body)).into_response()
}

async fn share_file(
    axum::extract::State(core): axum::extract::State<Core>,
    axum::extract::Path((token, _name)): axum::extract::Path<(String, String)>,
) -> axum::response::Response {
    use axum::http::{StatusCode, header};
    use axum::response::IntoResponse;
    let Some((item, path)) = shared_item(&core, &token) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let file = match tokio::fs::File::open(&path).await {
        Ok(f) => f,
        Err(_) => return StatusCode::NOT_FOUND.into_response(),
    };
    let len = file.metadata().await.map(|m| m.len()).unwrap_or(0);
    let body = axum::body::Body::from_stream(tokio_util::io::ReaderStream::new(file));
    let mut res = axum::response::Response::new(body);
    let h = res.headers_mut();
    let mime = match convert::extension(&item.file_name).as_str() {
        "epub" => "application/epub+zip",
        "pdf" => "application/pdf",
        _ => "application/octet-stream",
    };
    h.insert(header::CONTENT_TYPE, mime.parse().unwrap());
    h.insert(header::CONTENT_LENGTH, len.to_string().parse().unwrap());
    let ascii: String = item.file_name.chars().map(|c| if c.is_ascii_alphanumeric() || " .-_()".contains(c) { c } else { '_' }).collect();
    let encoded = percent_encoding::utf8_percent_encode(&item.file_name, percent_encoding::NON_ALPHANUMERIC);
    if let Ok(v) = format!("inline; filename=\"{ascii}\"; filename*=UTF-8''{encoded}").parse() {
        h.insert(header::CONTENT_DISPOSITION, v);
    }
    res
}

fn page(title: &str, body: &str) -> String {
    format!(
        "<!doctype html><html lang=\"pt-BR\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>{} · Destino</title><style>\
body{{font-family:-apple-system,system-ui,sans-serif;background:#0f1220;color:#eef0f8;margin:0;display:flex;min-height:100vh;align-items:center;justify-content:center;text-align:center}}\
main{{max-width:520px;padding:32px}}.book{{font-size:64px}}h1{{font-size:22px;line-height:1.3;word-break:break-word}}.size{{color:#9aa3c0;margin-top:-6px}}\
.btn{{display:inline-block;margin:18px 0;padding:16px 28px;border-radius:14px;background:#5b6cff;color:#fff;font-size:19px;font-weight:600;text-decoration:none}}\
p{{color:#c9cee3;font-size:16px;line-height:1.5}}</style></head><body><main>{body}</main></body></html>",
        html_escape(title)
    )
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn human_size(b: u64) -> String {
    let mb = b as f64 / (1024.0 * 1024.0);
    if mb >= 1.0 {
        format!("{mb:.1} MB").replace('.', ",")
    } else {
        format!("{} KB", (b / 1024).max(1))
    }
}

/// The computer's address on the local network (the one it reaches the internet through).
pub(crate) fn lan_ip() -> Option<std::net::IpAddr> {
    let s = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("8.8.8.8:80").ok()?;
    let ip = s.local_addr().ok()?.ip();
    (!ip.is_loopback() && !ip.is_unspecified()).then_some(ip)
}

pub(crate) fn random_token() -> String {
    let mut b = [0u8; 12];
    let _ = getrandom::fill(&mut b);
    hex::encode(b)
}

pub(crate) fn qr_svg(url: &str) -> Result<String> {
    let code = qrcode::QrCode::new(url.as_bytes()).map_err(|e| anyhow!("QR code: {e}"))?;
    Ok(code
        .render::<qrcode::render::svg::Color>()
        .min_dimensions(240, 240)
        .quiet_zone(true)
        .dark_color(qrcode::render::svg::Color("#000000"))
        .light_color(qrcode::render::svg::Color("#ffffff"))
        .build())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    async fn core_in(dir: &Path) -> Core {
        Core::start(crate::manager::CoreOptions { data_dir: dir.join("data"), ipc: false, clipboard: false }).await.unwrap()
    }

    /// The download window asked for a book: once downloaded only the EPUB stays, and the iPad
    /// gets a page with the book.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_downloaded_text_becomes_a_book_for_the_ipad() {
        if prism_video::tools::which("pandoc").is_none() {
            eprintln!("pandoc ausente: teste pulado");
            return;
        }
        let server = prism_testserver::TestServer::start(Default::default()).await.unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let core = core_in(tmp.path()).await;
        let mut events = core.subscribe();
        let dir = tmp.path().join("dl");
        let items = core
            .add_items(
                vec![super::super::capture::NewItem {
                    url: server.url("/file/Historia.txt?size=4000"),
                    save_dir: Some(dir.clone()),
                    convert: crate::model::ConvertChoice { to: "epub".into(), ipad: true }.into_state(),
                    ..Default::default()
                }],
                super::super::capture::StartMode::Now,
            )
            .unwrap();
        let id = items[0].id.clone();
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(30);
        loop {
            match tokio::time::timeout_at(deadline, events.recv()).await {
                Ok(Ok(CoreEvent::ShareBook { id: shared })) if shared == id => break,
                Ok(Ok(CoreEvent::Notify { title, body })) => panic!("{title}: {body}"),
                Ok(_) => {}
                Err(_) => panic!("no book: {:?}", core.item(&id).unwrap().extra.convert),
            }
        }
        let item = core.item(&id).unwrap();
        assert_eq!(item.file_name, "Historia.epub");
        assert!(dir.join("Historia.epub").is_file());
        assert!(!dir.join("Historia.txt").exists(), "only the converted file stays");
        let c = item.extra.convert.unwrap();
        assert_eq!((c.state.as_str(), c.original.as_deref()), ("done", Some("Historia.txt")));

        // The iPad's page and the book (the address is this computer's on the network).
        let link = match core.share_book(&id).await {
            Ok(l) => l,
            Err(e) => {
                eprintln!("sem rede local: {e:#}");
                return;
            }
        };
        assert!(link.qr_svg.starts_with("<?xml") || link.qr_svg.contains("<svg"));
        let local = link.url.replacen(&link.url.split('/').nth(2).unwrap().split(':').next().unwrap().to_string(), "127.0.0.1", 1);
        let page = reqwest::get(&local).await.unwrap().text().await.unwrap();
        assert!(page.contains("Historia.epub") && page.contains("Abrir no app Livros"));
        let res = reqwest::get(format!("{local}/Historia.epub")).await.unwrap();
        assert_eq!(res.headers()["content-type"], "application/epub+zip");
        let bytes = res.bytes().await.unwrap();
        assert_eq!(&bytes[..2], b"PK");
        core.shutdown().await;
    }

    /// "Convert to…" on a finished download that can't be converted says why.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn an_unknown_conversion_is_refused() {
        let server = prism_testserver::TestServer::start(Default::default()).await.unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let core = core_in(tmp.path()).await;
        let items = core
            .add_items(
                vec![super::super::capture::NewItem { url: server.url("/file/a.zip?size=100"), save_dir: Some(tmp.path().join("dl")), ..Default::default() }],
                super::super::capture::StartMode::Later,
            )
            .unwrap();
        assert!(core.convert_item(&items[0].id, "pdf", false).is_err());
        core.shutdown().await;
    }
}
