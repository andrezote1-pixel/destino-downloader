//! Destino: the phone's page. On the home Wi-Fi, the iPhone opens a page served by Destino
//! (a QR code shows its address) to send links to the computer and follow the downloads; an
//! iPhone Shortcut can send the link of whatever is being shared, straight from "Share".

use anyhow::{Context, Result, bail};
use axum::extract::{Path, RawQuery, State};
use axum::http::StatusCode;
use axum::response::{Html, IntoResponse, Json, Response};
use serde::Deserialize;

use super::Core;
use super::capture::{NewItem, StartMode, VideoDecision, is_torrent_link, is_video_page};
use crate::hosters;
use crate::model::{DownloadItem, Status};

/// What the "Phone" window shows.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PhoneLink {
    /// The page to open on the phone (the QR code).
    pub url: String,
    pub qr_svg: String,
    /// For an iPhone Shortcut (home or away): this address followed by the encoded link.
    pub add_url: String,
}

/// Where links sent from outside the home go through (a free notification service; the
/// channel's name is the secret).
fn relay_base() -> String {
    std::env::var("DESTINO_RELAY_BASE").unwrap_or_else(|_| "https://ntfy.sh".into())
}

fn new_topic() -> String {
    format!("destino-{}", super::convert::random_token())
}

impl Core {
    /// Turns the phone's page on (a secret address the first time) and returns its address.
    pub async fn phone_link(&self) -> Result<PhoneLink> {
        let s = self.settings();
        if s.phone.token.is_empty() || s.phone.relay_topic.is_empty() || !s.phone.enabled {
            let token = if s.phone.token.is_empty() { super::convert::random_token() } else { s.phone.token.clone() };
            let topic = if s.phone.relay_topic.is_empty() { new_topic() } else { s.phone.relay_topic.clone() };
            self.update_settings(&serde_json::json!({"phone": {"enabled": true, "token": token, "relayTopic": topic}}))?;
            self.relay_start();
        }
        let s = self.settings().phone;
        let ip = super::convert::lan_ip().context("o computador não está conectado a uma rede (Wi-Fi ou cabo)")?;
        let port = self.share_server().await?;
        let url = format!("http://{ip}:{port}/m/{}", s.token);
        Ok(PhoneLink {
            qr_svg: super::convert::qr_svg(&url)?,
            add_url: format!("{}/{}/publish?message=", relay_base(), s.relay_topic),
            url,
        })
    }

    /// A new secret address: the old page and Shortcut stop working.
    pub async fn phone_new_address(&self) -> Result<PhoneLink> {
        self.update_settings(&serde_json::json!({"phone": {"token": super::convert::random_token(), "relayTopic": new_topic(), "relaySince": "", "enabled": true}}))?;
        self.relay_start();
        self.phone_link().await
    }

    pub fn phone_off(&self) -> Result<()> {
        self.update_settings(&serde_json::json!({"phone": {"enabled": false}}))?;
        Ok(())
    }

    /// A link sent from the phone: downloaded right away with the usual choices (the best
    /// quality of a video, every file of a shared folder, every file of a torrent).
    pub async fn phone_add(&self, link: &str) -> Result<String> {
        let link = link.trim();
        let ok_scheme = link.starts_with("magnet:") || url::Url::parse(link).is_ok_and(|u| matches!(u.scheme(), "http" | "https" | "ftp"));
        if !ok_scheme {
            bail!("isso não parece um link");
        }
        if is_torrent_link(link) {
            let name = url::Url::parse(link)
                .ok()
                .and_then(|u| u.query_pairs().find(|(k, _)| k == "dn").map(|(_, v)| v.into_owned()))
                .unwrap_or_else(|| "Torrent".into());
            let item = self.add_torrent(prism_torrent::TorrentSource::Url(link.to_string()), name, None, None, None, None, StartMode::Now)?;
            return Ok(format!("Baixando: {}", item.file_name));
        }
        if let Some(h) = hosters::detect(link) {
            let r = hosters::resolve(&h).await?;
            let n = r.files.len();
            let items: Vec<NewItem> = r
                .files
                .into_iter()
                .map(|f| NewItem {
                    url: f.url,
                    file_name: f.name.map(|x| super::sanitize_name(&x.replace('/', " - "))),
                    size: f.size,
                    referer: Some(link.to_string()),
                    mega: f.mega_key,
                    ..Default::default()
                })
                .collect();
            let added = self.add_items(items, StartMode::Now)?;
            return Ok(if n == 1 {
                format!("Baixando: {}", added.first().map(|i| i.file_name.as_str()).unwrap_or(""))
            } else {
                format!("Baixando {n} arquivos de {}", r.title.unwrap_or_else(|| hosters::site_name(&h).to_string()))
            });
        }
        let link = crate::clipboard::telegram_post_url(link).unwrap_or_else(|| link.to_string());
        if is_video_page(&link) {
            let items = self.confirm_video(VideoDecision {
                page_url: link.clone(),
                choice: serde_json::Value::Null,
                options: serde_json::json!({}),
                mode: StartMode::Now,
                ..Default::default()
            })?;
            return Ok(format!("Baixando o vídeo{}", items.first().map(|i| format!(": {}", i.file_name)).unwrap_or_default()));
        }
        let items = self.add_items(vec![NewItem { url: link, ..Default::default() }], StartMode::Now)?;
        Ok(format!("Baixando: {}", items.first().map(|i| i.file_name.as_str()).unwrap_or("")))
    }

    /// The most recent downloads with live progress (the phone's page and the iPhone app).
    pub fn phone_items(&self) -> Vec<serde_json::Value> {
        let core = self;
        let (mut list, live): (Vec<DownloadItem>, std::collections::HashMap<String, crate::model::Progress>) = {
            let st = core.0.state.lock();
            let list = st.items.values().filter(|i| !i.trashed).cloned().collect();
            let live = st
                .jobs
                .iter()
                .filter_map(|(id, j)| st.items.get(id).map(|i| (id.clone(), j.progress(i))))
                .collect();
            (list, live)
        };
        list.sort_by(|a, b| b.added_at.cmp(&a.added_at));
        list.truncate(40);
        let out: Vec<serde_json::Value> = list
            .iter()
            .map(|i| {
                let p = live.get(&i.id);
                let downloaded = p.map(|p| p.downloaded).unwrap_or(i.downloaded);
                let size = p.and_then(|p| p.size).or(i.size);
                let status = p.map(|p| p.status).unwrap_or(i.status);
                serde_json::json!({
                    "id": i.id,
                    "name": i.file_name,
                    "status": status_word(status),
                    "active": status.is_active(),
                    "paused": matches!(status, Status::Paused | Status::Idle | Status::Failed),
                    "done": status == Status::Completed,
                    "downloaded": downloaded,
                    "size": size,
                    "speed": p.map(|p| p.speed).unwrap_or(0),
                    "eta": p.and_then(|p| p.eta_secs),
                    "file": status == Status::Completed && i.path().is_file(),
                    "torrent": i.kind == crate::model::ItemKind::Torrent,
                    "error": i.error.clone(),
                })
            })
            .collect();
        out
    }

    /// Video pages (YouTube, Instagram…) need yt-dlp, which only the computer has.
    pub fn link_needs_computer(link: &str) -> bool {
        let link = crate::clipboard::telegram_post_url(link).unwrap_or_else(|| link.to_string());
        hosters::detect(&link).is_none() && is_video_page(&link)
    }

    fn phone_allowed(&self, token: &str) -> bool {
        let s = self.settings();
        s.phone.enabled && !s.phone.token.is_empty() && s.phone.token == token
    }

    /// Starts the page's server when it was on before (after a restart).
    pub(crate) fn phone_on_start(&self) {
        if self.settings().phone.enabled {
            self.relay_start();
            let core = self.clone();
            tokio::spawn(async move {
                if let Err(e) = core.share_server().await {
                    tracing::warn!("phone page: {e:#}");
                }
            });
        }
    }
}

impl Core {
    /// Listens to the secret channel for links sent from anywhere (one listener at a time).
    fn relay_start(&self) {
        if self.0.share.relay_running.swap(true, std::sync::atomic::Ordering::SeqCst) {
            return;
        }
        let weak = std::sync::Arc::downgrade(&self.0);
        tokio::spawn(async move {
            let client = match reqwest::Client::builder()
                .user_agent(concat!("DestinoDownloader/", env!("CARGO_PKG_VERSION")))
                .connect_timeout(std::time::Duration::from_secs(20))
                .build()
            {
                Ok(c) => c,
                Err(_) => return,
            };
            let mut wait = 2u64;
            loop {
                let Some(inner) = weak.upgrade() else { break };
                let core = Core(inner);
                let s = core.settings().phone;
                if !s.enabled || s.relay_topic.is_empty() {
                    drop(core);
                    tokio::time::sleep(std::time::Duration::from_secs(20)).await;
                    continue;
                }
                match core.relay_listen(&client, &s.relay_topic, &s.relay_since).await {
                    Ok(()) => wait = 2,
                    Err(e) => {
                        tracing::info!("phone relay: {e:#}");
                        wait = (wait * 2).min(120);
                    }
                }
                drop(core);
                tokio::time::sleep(std::time::Duration::from_secs(wait)).await;
            }
        });
    }

    /// One connection to the channel: takes each link as it arrives (and the ones sent while
    /// the computer was off), until the channel changes or the connection drops.
    async fn relay_listen(&self, client: &reqwest::Client, topic: &str, since: &str) -> Result<()> {
        use futures_util::StreamExt;
        let since = if since.is_empty() { "now" } else { since };
        let url = format!("{}/{topic}/json?since={since}", relay_base());
        let resp = client.get(url).send().await?.error_for_status()?;
        let mut stream = resp.bytes_stream();
        let mut buf = Vec::new();
        while let Some(chunk) = stream.next().await {
            buf.extend_from_slice(&chunk?);
            while let Some(pos) = buf.iter().position(|b| *b == b'\n') {
                let line: Vec<u8> = buf.drain(..=pos).collect();
                let Ok(ev) = serde_json::from_slice::<serde_json::Value>(&line) else { continue };
                let now = self.settings().phone;
                if !now.enabled || now.relay_topic != topic {
                    return Ok(()); // turned off, or a new address
                }
                if ev.get("event").and_then(|e| e.as_str()) != Some("message") {
                    continue;
                }
                if let Some(id) = ev.get("id").and_then(|i| i.as_str()) {
                    let _ = self.update_settings(&serde_json::json!({"phone": {"relaySince": id}}));
                }
                let text = ev.get("message").and_then(|m| m.as_str()).unwrap_or_default();
                for link in links_in(text) {
                    let result = self.phone_add(&link).await;
                    let body = match &result {
                        Ok(m) => m.clone(),
                        Err(e) => format!("{e:#}"),
                    };
                    tracing::info!(%link, "link from the phone: {body}");
                    self.emit(crate::events::CoreEvent::Notify {
                        title: if result.is_ok() { "Recebido do celular".into() } else { "Link do celular não baixou".into() },
                        body,
                    });
                }
            }
        }
        Ok(())
    }
}

/// The links in a message (a Shortcut may send a page's title with the link).
pub(crate) fn links_in(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for t in text.split_whitespace() {
        let t = t.trim_matches(|c| matches!(c, '"' | '\'' | '<' | '>' | '(' | ')'));
        let decoded = if t.starts_with("http%3A") || t.starts_with("https%3A") || t.starts_with("magnet%3A") {
            percent_encoding::percent_decode_str(t).decode_utf8_lossy().into_owned()
        } else {
            t.to_string()
        };
        if (decoded.starts_with("http://") || decoded.starts_with("https://") || decoded.starts_with("magnet:")) && !out.contains(&decoded) {
            out.push(decoded);
        }
    }
    out
}

pub(crate) fn routes() -> axum::Router<Core> {
    use axum::routing::{get, post};
    axum::Router::new()
        .route("/m/{token}", get(page))
        .route("/m/{token}/manifest.json", get(manifest))
        .route("/m/{token}/icon.png", get(icon))
        .route("/m/{token}/add", get(add_get))
        .route("/m/{token}/api/add", post(add_post))
        .route("/m/{token}/api/items", get(items))
        .route("/m/{token}/api/items/{id}/{action}", post(item_action))
        .route("/m/{token}/file/{id}", get(item_file))
}

fn denied() -> Response {
    (StatusCode::NOT_FOUND, Html(PAGE_GONE)).into_response()
}

async fn page(State(core): State<Core>, Path(token): Path<String>) -> Response {
    if !core.phone_allowed(&token) {
        return denied();
    }
    Html(PAGE).into_response()
}

async fn manifest(State(core): State<Core>, Path(token): Path<String>) -> Response {
    if !core.phone_allowed(&token) {
        return denied();
    }
    Json(serde_json::json!({
        "name": "Destino Downloader",
        "short_name": "Destino",
        "start_url": format!("/m/{token}"),
        "display": "standalone",
        "background_color": "#0c1411",
        "theme_color": "#0c1411",
        "icons": [{"src": format!("/m/{token}/icon.png"), "sizes": "256x256", "type": "image/png"}],
    }))
    .into_response()
}

async fn icon(State(core): State<Core>, Path(token): Path<String>) -> Response {
    if !core.phone_allowed(&token) {
        return denied();
    }
    ([(axum::http::header::CONTENT_TYPE, "image/png")], ICON).into_response()
}

#[derive(Deserialize)]
struct AddBody {
    url: String,
}

/// For the iPhone Shortcut (and a link opened by hand): `…/add?url=<link>`.
async fn add_get(State(core): State<Core>, Path(token): Path<String>, RawQuery(q): RawQuery) -> Response {
    if !core.phone_allowed(&token) {
        return denied();
    }
    let (ok, msg) = match q.as_deref().and_then(link_of_query) {
        Some(u) => match core.phone_add(&u).await {
            Ok(m) => (true, m),
            Err(e) => (false, format!("{e:#}")),
        },
        None => (false, "Faltou o link".into()),
    };
    let body = format!(
        "<!doctype html><meta charset=utf-8><meta name=viewport content='width=device-width,initial-scale=1'><body style='font-family:-apple-system,system-ui;background:#0c1411;color:#e8f2ec;display:grid;place-items:center;min-height:90vh;text-align:center'><div><div style='font-size:56px'>{}</div><p style='font-size:18px'>{}</p></div>",
        if ok { "✅" } else { "⚠️" },
        html_escape(&msg)
    );
    (if ok { StatusCode::OK } else { StatusCode::BAD_REQUEST }, Html(body)).into_response()
}

async fn add_post(State(core): State<Core>, Path(token): Path<String>, Json(b): Json<AddBody>) -> Response {
    if !core.phone_allowed(&token) {
        return denied();
    }
    match core.phone_add(&b.url).await {
        Ok(m) => Json(serde_json::json!({"ok": true, "message": m})).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "message": format!("{e:#}")}))).into_response(),
    }
}

/// The most recent downloads, with live progress.
async fn items(State(core): State<Core>, Path(token): Path<String>) -> Response {
    if !core.phone_allowed(&token) {
        return denied();
    }
    Json(core.phone_items()).into_response()
}

async fn item_action(State(core): State<Core>, Path((token, id, action)): Path<(String, String, String)>) -> Response {
    if !core.phone_allowed(&token) {
        return denied();
    }
    let ids = vec![id];
    match action.as_str() {
        "pause" => core.pause_items(&ids),
        "resume" => core.start_items(&ids),
        _ => return StatusCode::BAD_REQUEST.into_response(),
    }
    Json(serde_json::json!({"ok": true})).into_response()
}

/// The link in `url=…`: everything after it, so a link that wasn't encoded (`…?v=X&t=1`) comes
/// whole; an encoded one is decoded.
pub(crate) fn link_of_query(q: &str) -> Option<String> {
    let rest = q.strip_prefix("url=").or_else(|| q.split_once("&url=").map(|(_, r)| r))?;
    let decoded = if rest.contains("://") || rest.starts_with("magnet:") {
        rest.to_string()
    } else {
        percent_encoding::percent_decode_str(&rest.replace('+', " ")).decode_utf8_lossy().into_owned()
    };
    let link = decoded.trim().to_string();
    (!link.is_empty()).then_some(link)
}

/// "Save on the iPhone": the finished file itself (Safari saves it in Files).
async fn item_file(State(core): State<Core>, Path((token, id)): Path<(String, String)>) -> Response {
    use axum::http::header;
    if !core.phone_allowed(&token) {
        return denied();
    }
    let Some(item) = core.item(&id).filter(|i| i.status == Status::Completed) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let path = item.path();
    let Ok(file) = tokio::fs::File::open(&path).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let len = file.metadata().await.map(|m| m.len()).unwrap_or(0);
    let mut res = Response::new(axum::body::Body::from_stream(tokio_util::io::ReaderStream::new(file)));
    let h = res.headers_mut();
    h.insert(header::CONTENT_TYPE, "application/octet-stream".parse().unwrap());
    h.insert(header::CONTENT_LENGTH, len.to_string().parse().unwrap());
    let ascii: String = item.file_name.chars().map(|c| if c.is_ascii_alphanumeric() || " .-_()".contains(c) { c } else { '_' }).collect();
    let encoded = percent_encoding::utf8_percent_encode(&item.file_name, percent_encoding::NON_ALPHANUMERIC);
    if let Ok(v) = format!("attachment; filename=\"{ascii}\"; filename*=UTF-8''{encoded}").parse() {
        h.insert(header::CONTENT_DISPOSITION, v);
    }
    res
}

fn status_word(s: Status) -> &'static str {
    match s {
        Status::Idle => "Parado",
        Status::Queued => "Na fila",
        Status::Connecting => "Conectando",
        Status::Downloading => "Baixando",
        Status::Retrying => "Tentando de novo",
        Status::Paused => "Pausado",
        Status::Processing => "Finalizando",
        Status::Completed => "Concluído",
        Status::Failed => "Falhou",
    }
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

const ICON: &[u8] = include_bytes!("../../../../app/src-tauri/icons/128x128@2x.png");

const PAGE_GONE: &str = "<!doctype html><meta charset=utf-8><meta name=viewport content='width=device-width,initial-scale=1'><body style='font-family:-apple-system,system-ui;background:#0c1411;color:#e8f2ec;text-align:center;padding:40px'><h2>Endereço desativado</h2><p>Abra <b>Ferramentas › Celular</b> no Destino Downloader e aponte a câmera para o QR code de novo.</p>";

const PAGE: &str = r##"<!doctype html>
<html lang="pt-BR"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1,viewport-fit=cover">
<meta name="apple-mobile-web-app-capable" content="yes">
<meta name="apple-mobile-web-app-status-bar-style" content="black-translucent">
<meta name="apple-mobile-web-app-title" content="Destino">
<meta name="theme-color" content="#0c1411">
<link rel="manifest" href="manifest.json">
<link rel="apple-touch-icon" href="icon.png">
<title>Destino</title>
<style>
:root{--bg:#0c1411;--card:#15201b;--line:#243229;--txt:#e8f2ec;--dim:#8fa69a;--acc:#22c55e;--warn:#f59e0b}
*{box-sizing:border-box}body{margin:0;font-family:-apple-system,system-ui,sans-serif;background:var(--bg);color:var(--txt);padding:calc(env(safe-area-inset-top) + 14px) 14px 40px}
h1{font-size:22px;margin:4px 2px 14px;display:flex;align-items:center;gap:10px}h1 img{width:34px;height:34px;border-radius:9px}
form{display:flex;gap:8px;margin-bottom:6px}input{flex:1;min-width:0;font-size:16px;padding:14px;border-radius:12px;border:1px solid var(--line);background:var(--card);color:var(--txt)}
button{font-size:16px;font-weight:600;border:0;border-radius:12px;padding:0 18px;background:var(--acc);color:#04130a}
#msg{min-height:22px;font-size:14px;color:var(--dim);margin:6px 2px 14px}#msg.err{color:var(--warn)}
.it{background:var(--card);border:1px solid var(--line);border-radius:14px;padding:12px 12px 10px;margin-bottom:10px}
.top{display:flex;gap:10px;align-items:flex-start}.name{flex:1;font-size:15px;line-height:1.3;word-break:break-word}
.btn{font-size:13px;padding:7px 12px;border-radius:9px;background:#22352b;color:var(--txt);font-weight:600;text-decoration:none;white-space:nowrap}
.bar{height:6px;background:#22352b;border-radius:4px;margin:9px 0 6px;overflow:hidden}.bar i{display:block;height:100%;background:var(--acc)}
.sub{font-size:12.5px;color:var(--dim)}.done .bar i{background:#4ade80}
.empty{color:var(--dim);text-align:center;padding:30px 0}
</style></head><body>
<h1><img src="icon.png" alt="">Destino Downloader</h1>
<form id="f"><input id="u" type="url" inputmode="url" placeholder="Cole o link aqui" autocomplete="off" autocapitalize="off"><button>Baixar</button></form>
<div id="msg"></div>
<div id="list"><div class="empty">Carregando…</div></div>
<script>
const base=location.pathname.replace(/\/$/,'');
const $=s=>document.querySelector(s);
const size=b=>b==null?'?':b>=1073741824?(b/1073741824).toFixed(2).replace('.',',')+' GB':b>=1048576?(b/1048576).toFixed(1).replace('.',',')+' MB':Math.max(1,Math.round(b/1024))+' KB';
const time=s=>s==null?'':s>=3600?Math.floor(s/3600)+' h '+Math.round(s%3600/60)+' min':s>=60?Math.round(s/60)+' min':s+' s';
function say(t,err){const m=$('#msg');m.textContent=t;m.className=err?'err':''}
$('#f').onsubmit=async e=>{e.preventDefault();const url=$('#u').value.trim();if(!url)return;say('Enviando…');
 try{const r=await fetch(base+'/api/add',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({url})});const j=await r.json();say(j.message,!j.ok);if(j.ok)$('#u').value='';load()}catch(_){say('O computador não respondeu. Ele está ligado e no mesmo Wi-Fi?',true)}};
async function act(id,a){await fetch(base+'/api/items/'+id+'/'+a,{method:'POST'});load()}
function esc(s){return s.replace(/[&<>"]/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;'}[c]))}
async function load(){try{const r=await fetch(base+'/api/items');if(!r.ok){$('#list').innerHTML='<div class="empty">Endereço desativado no computador.</div>';return}
 const items=await r.json();if(!items.length){$('#list').innerHTML='<div class="empty">Nenhum download ainda.</div>';return}
 $('#list').innerHTML=items.map(i=>{const pct=i.size?Math.min(100,i.downloaded/i.size*100):(i.done?100:0);
  const sub=i.done?'Concluído · '+size(i.size??i.downloaded):i.active?i.status+' · '+size(i.downloaded)+' de '+size(i.size)+(i.speed?' · '+size(i.speed)+'/s':'')+(i.eta?' · faltam '+time(i.eta):''):i.status+(i.size?' · '+Math.round(pct)+'%':'');
  const b=i.active?`<button class="btn" onclick="act('${i.id}','pause')">Pausar</button>`:(!i.done&&i.paused?`<button class="btn" onclick="act('${i.id}','resume')">Continuar</button>`:(i.file?`<a class="btn" href="${base}/file/${i.id}">Salvar no iPhone</a>`:''));
  return `<div class="it ${i.done?'done':''}"><div class="top"><div class="name">${esc(i.name||'…')}</div>${b}</div><div class="bar"><i style="width:${pct}%"></i></div><div class="sub">${sub}</div></div>`}).join('')}catch(_){}}
load();setInterval(()=>{if(!document.hidden)load()},2000);
</script></body></html>"##;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_come_out_of_a_message() {
        assert_eq!(links_in("Vídeo legal https://youtu.be/abc123xyz e https://youtu.be/abc123xyz"), vec!["https://youtu.be/abc123xyz"]);
        assert_eq!(links_in("https%3A%2F%2Fmega.nz%2Ffile%2FAb%23Key"), vec!["https://mega.nz/file/Ab#Key"]);
        assert_eq!(links_in("magnet:?xt=urn:btih:abc"), vec!["magnet:?xt=urn:btih:abc"]);
        assert!(links_in("bom dia").is_empty());
    }

    /// Away from home: a link sent to the secret channel is downloaded (a stand-in for ntfy.sh).
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_link_sent_from_anywhere_is_downloaded() {
        let server = prism_testserver::TestServer::start(Default::default()).await.unwrap();
        let file = server.url("/file/longe.pdf?size=1000");
        // The channel: one message, then the connection stays open.
        let msg = serde_json::json!({"id": "m1", "event": "message", "topic": "t", "message": format!("olha {file}")}).to_string();
        let app = axum::Router::new().route(
            "/{topic}/json",
            axum::routing::get(move || {
                let body = format!("{{\"event\":\"open\"}}\n{msg}\n");
                async move {
                    use futures_util::StreamExt;
                    let stream = futures_util::stream::once(async move { Ok::<_, std::io::Error>(body) })
                        .chain(futures_util::stream::pending::<Result<String, std::io::Error>>());
                    axum::body::Body::from_stream(stream)
                }
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        // SAFETY: only this test reads the variable.
        unsafe { std::env::set_var("DESTINO_RELAY_BASE", format!("http://{addr}")) };
        let tmp = tempfile::tempdir().unwrap();
        let core = Core::start(crate::manager::CoreOptions { data_dir: tmp.path().join("data"), ipc: false, clipboard: false }).await.unwrap();
        core.update_settings(&serde_json::json!({"downloads": {"defaultDir": tmp.path().join("dl")}, "phone": {"enabled": true, "token": "x", "relayTopic": "t"}})).unwrap();
        core.relay_start();
        let mut found = None;
        for _ in 0..100 {
            found = core.0.state.lock().items.values().find(|i| i.file_name == "longe.pdf").map(|i| i.id.clone());
            if found.is_some() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        assert!(found.is_some(), "the link from the channel was not added");
        assert_eq!(core.settings().phone.relay_since, "m1");
        core.shutdown().await;
    }

    #[test]
    fn the_shortcuts_link_comes_whole() {
        assert_eq!(link_of_query("url=https%3A%2F%2Fmega.nz%2Ffile%2FAb%23Key").as_deref(), Some("https://mega.nz/file/Ab#Key"));
        assert_eq!(link_of_query("url=https://www.youtube.com/watch?v=abc&t=10").as_deref(), Some("https://www.youtube.com/watch?v=abc&t=10"));
        assert_eq!(link_of_query("url="), None);
        assert_eq!(link_of_query("x=1"), None);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn the_phone_sends_a_link_and_sees_it_downloading() {
        let server = prism_testserver::TestServer::start(Default::default()).await.unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let core = Core::start(crate::manager::CoreOptions { data_dir: tmp.path().join("data"), ipc: false, clipboard: false }).await.unwrap();
        core.update_settings(&serde_json::json!({"downloads": {"defaultDir": tmp.path().join("dl")}})).unwrap();
        let link = match core.phone_link().await {
            Ok(l) => l,
            Err(e) => {
                eprintln!("sem rede local: {e:#}");
                return;
            }
        };
        assert!(link.add_url.ends_with("/publish?message="));
        let host = link.url.split('/').nth(2).unwrap().to_string();
        let port = host.rsplit(':').next().unwrap();
        let local = link.url.replace(&host, &format!("127.0.0.1:{port}"));
        let c = reqwest::Client::new();
        let page = c.get(&local).send().await.unwrap().text().await.unwrap();
        assert!(page.contains("Cole o link aqui"));
        // A wrong address shows nothing.
        let wrong = local.replace("/m/", "/m/x");
        assert_eq!(c.get(&wrong).send().await.unwrap().status(), 404);
        // The Shortcut's way: …/add?url=
        let file = server.url("/file/doc.pdf?size=300000");
        let add = url::Url::parse_with_params(&format!("{local}/add"), &[("url", file.as_str())]).unwrap();
        let r = c.get(add).send().await.unwrap();
        assert_eq!(r.status(), 200, "{}", r.text().await.unwrap());
        // The list shows it.
        let list: serde_json::Value = c.get(format!("{local}/api/items")).send().await.unwrap().json().await.unwrap();
        assert_eq!(list[0]["name"], "doc.pdf");
        // Not a link.
        let r = c.post(format!("{local}/api/add")).json(&serde_json::json!({"url": "bom dia"})).send().await.unwrap();
        assert_eq!(r.status(), 400);
        // "Save on the iPhone" once it finished.
        let id = list[0]["id"].as_str().unwrap().to_string();
        for _ in 0..100 {
            if core.item(&id).is_some_and(|i| i.status == Status::Completed) {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        let f = c.get(format!("{local}/file/{id}")).send().await.unwrap();
        assert_eq!(f.status(), 200);
        assert!(f.headers()["content-disposition"].to_str().unwrap().starts_with("attachment"));
        assert_eq!(f.bytes().await.unwrap().len(), 300000);
        // A new address locks out the old one.
        core.phone_new_address().await.unwrap();
        assert_eq!(c.get(&local).send().await.unwrap().status(), 404);
        core.shutdown().await;
    }
}
