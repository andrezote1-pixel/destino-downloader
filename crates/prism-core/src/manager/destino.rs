//! Destino Downloader: what it adds on top of Prism's core.
//!
//! * **Finish action per download** — shut down, sleep… when one download finishes (the queues
//!   already had it).
//! * **Download in order** — HTTP downloads keep their connections in a train from the start
//!   of the file; torrents read their biggest file in order.
//! * **Unpacking** — finished .zip, .7z and .rar archives (volumes included) unpack by
//!   themselves, trying the saved passwords (kept protected for this Windows user).
//! * **Sharing torrents** — a finished torrent keeps sharing while the program is open, until
//!   the ratio or the time set in Settings.
//! * **Watching while downloading** — a small local server hands a player the bytes already on
//!   disk and asks the download for the part the player waits for.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use parking_lot::Mutex;
use tokio_util::sync::CancellationToken;

use super::Core;
use crate::archive::{self, Extracted};
use crate::events::CoreEvent;
use crate::model::{DownloadItem, ExtractState, ItemKind, PostAction, SeedState, Status};

/// Whether a link answers (see [`Core::check_links`]).
#[derive(Debug, Clone, Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkCheck {
    pub url: String,
    pub online: bool,
    pub file_name: Option<String>,
    pub size: Option<u64>,
    pub error: Option<String>,
}

#[derive(Default)]
pub(crate) struct DestinoState {
    /// Finished torrents still sharing, by item id.
    seeders: Mutex<HashMap<String, CancellationToken>>,
    /// Watch links: token → item id.
    streams: Mutex<HashMap<String, String>>,
    /// Port of the local server that hands files to players.
    server: tokio::sync::OnceCell<u16>,
    /// Archives being unpacked (the id of the item that holds the state).
    extracting: Mutex<HashSet<String>>,
}

impl Core {
    // ----- small helpers ------------------------------------------------------------------

    /// Changes an item and tells the UI, without writing it to the database (frequent updates).
    fn touch_item(&self, id: &str, f: impl FnOnce(&mut DownloadItem)) {
        let item = {
            let mut st = self.0.state.lock();
            let Some(i) = st.items.get_mut(id) else {
                return;
            };
            f(i);
            let item = i.clone();
            st.dirty.insert(id.to_string());
            item
        };
        self.emit(CoreEvent::ItemUpdated(item));
    }

    // ----- finish action per download -----------------------------------------------------

    /// What to do once each of `ids` finishes (`None` or `PostAction::None`: nothing).
    pub fn set_finish_action(&self, ids: &[String], action: Option<PostAction>) {
        let action = action.filter(|a| *a != PostAction::None);
        for id in ids {
            self.with_item(id, |i| i.extra.on_complete = action.clone());
        }
    }

    /// Runs (and forgets) an item's finish action.
    fn run_item_action(&self, id: &str) {
        if let Some(Some(action)) = self.with_item(id, |i| i.extra.on_complete.take()) {
            tracing::info!(item = %id, "finish action of the download");
            self.run_post_action(action);
        }
    }

    /// Called once a download finished well: unpacks it if it's an archive, then runs its
    /// finish action (after unpacking, so the computer doesn't shut down halfway).
    pub(crate) fn after_finished(&self, item: &DownloadItem) {
        // Mega: the file comes encrypted; decrypted first, then the rest.
        if item.extra.mega.is_some() {
            let core = self.clone();
            let id = item.id.clone();
            tokio::spawn(async move {
                core.decrypt_mega(&id).await;
                if let Some(item) = core.item(&id)
                    && item.extra.mega.is_none()
                {
                    core.after_finished(&item);
                }
            });
            return;
        }
        // Instagram/Facebook: the sound came apart; the rest waits for it to be joined.
        if self.join_audio_later(item) {
            return;
        }
        self.finish_steps(item);
    }

    pub(crate) fn finish_steps(&self, item: &DownloadItem) {
        // The format picked in the download window: the rest waits for the converted file.
        if self.convert_later(item) {
            return;
        }
        // Lyrics of a song, or the Brazilian Portuguese subtitle of a film (in the background).
        self.find_subtitles_later(item, false);
        if !self.maybe_extract(item, None, false) {
            self.run_item_action(&item.id);
        }
    }

    // ----- audio that came apart -----------------------------------------------------------

    /// Downloads the page's separate audio track and joins it into the video (ffmpeg, no
    /// re-encoding). Returns whether it started.
    fn join_audio_later(&self, item: &DownloadItem) -> bool {
        let Some(track) = item.extra.audio_track.clone() else {
            return false;
        };
        if item.extra.merge.as_deref() == Some("done") {
            return false;
        }
        self.with_item(&item.id, |i| i.extra.merge = Some("running".into()));
        let core = self.clone();
        let item = item.clone();
        tokio::spawn(async move {
            let result = join_audio(&core, &item, &track).await;
            let state = match &result {
                Ok(size) => {
                    tracing::info!(file = %item.path().display(), "audio joined into the video");
                    let size = *size;
                    core.with_item(&item.id, |i| {
                        i.size = Some(size);
                        i.downloaded = size;
                    });
                    "done"
                }
                Err(e) => {
                    tracing::warn!("joining the audio failed: {e:#}");
                    core.emit(CoreEvent::Notify {
                        title: "Vídeo sem som".into(),
                        body: format!("Não foi possível juntar o áudio de {}: {e:#}", item.file_name),
                    });
                    "failed"
                }
            };
            core.with_item(&item.id, |i| i.extra.merge = Some(state.into()));
            if let Some(now) = core.item(&item.id) {
                core.finish_steps(&now);
            }
        });
        true
    }

    // ----- download in order --------------------------------------------------------------

    /// "Download in order" for `ids` (HTTP: connections in a train; torrents: pieces in order).
    pub fn set_sequential(&self, ids: &[String], on: bool) {
        for id in ids {
            self.with_item(id, |i| i.extra.sequential = on);
        }
    }

    // ----- unpacking ----------------------------------------------------------------------

    /// The saved archive passwords.
    pub fn archive_passwords(&self) -> Vec<String> {
        let blob = self.settings().extract.passwords_blob;
        if blob.is_empty() {
            return Vec::new();
        }
        hex::decode(blob)
            .ok()
            .and_then(|b| crate::platform::unprotect(&b))
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    /// Replaces the saved archive passwords (empty and repeated ones dropped).
    pub fn set_archive_passwords(&self, passwords: Vec<String>) -> Result<()> {
        let mut seen = HashSet::new();
        let list: Vec<String> = passwords
            .into_iter()
            .map(|p| p.trim_end_matches(['\r', '\n']).to_string())
            .filter(|p| !p.is_empty() && seen.insert(p.clone()))
            .collect();
        let blob = if list.is_empty() {
            String::new()
        } else {
            hex::encode(crate::platform::protect(&serde_json::to_vec(&list)?))
        };
        self.update_settings(&serde_json::json!({"extract": {"passwordsBlob": blob}}))?;
        Ok(())
    }

    /// The other files of the archive `item` belongs to, in the list (same folder and name).
    fn archive_family(&self, item: &DownloadItem) -> Option<(archive::ArchiveName, Vec<DownloadItem>)> {
        let info = archive::archive_name(&item.file_name)?;
        let st = self.0.state.lock();
        let family = st
            .items
            .values()
            .filter(|i| !i.trashed && i.save_dir == item.save_dir)
            .filter(|i| archive::archive_name(&i.file_name).is_some_and(|a| a.kind == info.kind && a.family == info.family))
            .cloned()
            .collect();
        Some((info, family))
    }

    /// Unpacks the archive `item` belongs to once every part of it is in. `manual`: asked by
    /// the user (also when automatic unpacking is off). Returns whether it started.
    pub(crate) fn maybe_extract(&self, item: &DownloadItem, password: Option<String>, manual: bool) -> bool {
        let settings = self.settings();
        if !manual && !settings.extract.auto {
            return false;
        }
        let Some((_, family)) = self.archive_family(item) else {
            return false;
        };
        // Wait for the other parts.
        if family.iter().any(|i| i.status != Status::Completed) {
            self.with_item(&item.id, |i| {
                i.extra.extract = Some(ExtractState { state: "waiting".into(), ..Default::default() });
            });
            return false;
        }
        let first = archive::volumes(&item.path()).into_iter().next().unwrap_or_else(|| item.path());
        let first_ok = first
            .file_name()
            .and_then(|n| archive::archive_name(&n.to_string_lossy()))
            .is_some_and(|a| a.first);
        if !first_ok || !first.exists() {
            return false;
        }
        // The state lives on the item of the first volume (or this one).
        let holder = family
            .iter()
            .find(|i| i.path() == first)
            .map(|i| i.id.clone())
            .unwrap_or_else(|| item.id.clone());
        let already = self.item(&holder).and_then(|i| i.extra.extract).map(|e| e.state);
        if !manual && matches!(already.as_deref(), Some("running" | "done" | "password")) {
            return false;
        }
        if !self.0.destino.extracting.lock().insert(holder.clone()) {
            return false;
        }
        // The other parts show where it stands too.
        for i in &family {
            if i.id != holder {
                self.with_item(&i.id, |x| x.extra.extract = None);
            }
        }
        self.with_item(&holder, |i| {
            i.extra.extract = Some(ExtractState { state: "running".into(), ..Default::default() });
        });
        let mut passwords = self.archive_passwords();
        if let Some(p) = password {
            passwords.insert(0, p);
        }
        let ids: Vec<String> = family.iter().map(|i| i.id.clone()).collect();
        let delete = settings.extract.delete_archives;
        let core = self.clone();
        tokio::task::spawn_blocking(move || {
            let dest = archive::destination(&first);
            let last = Mutex::new(Instant::now());
            let progress = |p: f32| {
                let mut at = last.lock();
                if at.elapsed() >= Duration::from_millis(400) {
                    *at = Instant::now();
                    core.touch_item(&holder, |i| {
                        if let Some(e) = i.extra.extract.as_mut() {
                            e.progress = p;
                        }
                    });
                }
            };
            let result = archive::extract(&first, &dest, &passwords, &progress);
            core.0.destino.extracting.lock().remove(&holder);
            let state = match result {
                Ok(Extracted::Done { dir, files }) => {
                    if delete {
                        archive::remove_volumes(&first);
                    }
                    tracing::info!(files, dir = %dir.display(), "archive unpacked");
                    ExtractState { state: "done".into(), progress: 1.0, dir: Some(dir), files, error: None }
                }
                Ok(Extracted::NeedsPassword) => {
                    let name = first.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    core.emit(CoreEvent::Notify {
                        title: "Senha necessária".into(),
                        body: format!("{name} precisa de senha para ser extraído."),
                    });
                    ExtractState { state: "password".into(), ..Default::default() }
                }
                Err(e) => {
                    tracing::warn!("unpacking failed: {e:#}");
                    ExtractState { state: "failed".into(), error: Some(format!("{e:#}")), ..Default::default() }
                }
            };
            let finished = state.state != "password";
            core.with_item(&holder, |i| i.extra.extract = Some(state));
            if finished {
                for id in &ids {
                    core.run_item_action(id);
                }
            }
        });
        true
    }

    /// Unpacks a finished archive now (menu "Extract", or the password the user typed).
    /// `remember` saves that password for the next archives.
    pub fn extract_now(&self, id: &str, password: Option<String>, remember: bool) -> Result<()> {
        let item = self.item(id).context("download não encontrado")?;
        if item.status != Status::Completed {
            bail!("o download ainda não terminou");
        }
        if archive::archive_name(&item.file_name).is_none() {
            bail!("este arquivo não é um .zip, .7z ou .rar");
        }
        if remember && let Some(p) = password.clone().filter(|p| !p.is_empty()) {
            let mut list = self.archive_passwords();
            list.insert(0, p);
            self.set_archive_passwords(list)?;
        }
        if !self.maybe_extract(&item, password, true) {
            bail!("as outras partes deste arquivo ainda estão baixando");
        }
        Ok(())
    }

    // ----- sharing finished torrents -------------------------------------------------------

    /// A finished torrent keeps sharing until the ratio or the time set in Settings, or until
    /// the user stops it. Then it leaves the session (its files stay).
    pub(crate) fn start_seeding(&self, id: &str, hash: &str) {
        let token = CancellationToken::new();
        if let Some(old) = self.0.destino.seeders.lock().insert(id.to_string(), token.clone()) {
            old.cancel();
        }
        let core = self.clone();
        let id = id.to_string();
        let hash = hash.to_string();
        tokio::spawn(async move {
            let started = Instant::now();
            let mut saved = Instant::now();
            let reason = loop {
                let Some(engine) = core.0.torrent.get() else {
                    break "user";
                };
                let Some(p) = engine.progress(&hash) else {
                    break "user";
                };
                let s = core.settings().torrent;
                let ratio = if p.total > 0 { p.uploaded as f64 / p.total as f64 } else { 0.0 };
                let state = SeedState {
                    active: true,
                    uploaded: p.uploaded,
                    upload_speed: p.upload_speed,
                    ratio,
                    peers: p.peers,
                    stopped: None,
                };
                if saved.elapsed() > Duration::from_secs(30) {
                    saved = Instant::now();
                    core.with_item(&id, |i| i.extra.seeding = Some(state));
                } else {
                    core.touch_item(&id, |i| i.extra.seeding = Some(state));
                }
                if !s.seed {
                    break "user";
                }
                if s.seed_ratio > 0.0 && ratio >= s.seed_ratio {
                    break "ratio";
                }
                if s.seed_minutes > 0 && started.elapsed() >= Duration::from_secs(u64::from(s.seed_minutes) * 60) {
                    break "time";
                }
                tokio::select! {
                    _ = tokio::time::sleep(Duration::from_secs(2)) => {}
                    _ = token.cancelled() => break "user",
                }
            };
            if let Some(engine) = core.0.torrent.get()
                && engine.is_managed(&hash)
                && engine.remove(&hash, false).await.is_err()
            {
                let _ = engine.pause(&hash).await;
            }
            core.0.destino.seeders.lock().remove(&id);
            core.with_item(&id, |i| {
                let mut st = i.extra.seeding.clone().unwrap_or_default();
                st.active = false;
                st.upload_speed = 0;
                st.peers = 0;
                st.stopped = Some(reason.into());
                i.extra.seeding = Some(st);
            });
            tracing::info!(item = %id, reason, "stopped sharing the torrent");
        });
    }

    /// Stops sharing a finished torrent.
    pub fn stop_seeding(&self, id: &str) {
        if let Some(t) = self.0.destino.seeders.lock().remove(id) {
            t.cancel();
        }
    }

    /// The info hash of a torrent still in the session (running or sharing).
    fn live_torrent(&self, item: &DownloadItem) -> Option<String> {
        if item.kind != ItemKind::Torrent {
            return None;
        }
        let running = self.0.state.lock().jobs.get(&item.id).and_then(|j| j.torrent_hash());
        let hash = running.or_else(|| super::jobs::torrent_hash(item))?;
        self.0.torrent.get()?.is_managed(&hash).then_some(hash)
    }

    // ----- link packages -------------------------------------------------------------------

    /// Asks the servers of a batch's links whether each file is there (name and size), six at
    /// a time, without downloading anything.
    pub async fn check_links(&self, batch_id: &str, urls: Vec<String>) -> Vec<LinkCheck> {
        use futures_util::StreamExt;
        let page = self.0.state.lock().batches.get(batch_id).map(|b| (b.page_url.clone(), b.entries.clone()));
        let (page_url, entries) = page.unwrap_or_default();
        let settings = self.settings();
        futures_util::stream::iter(urls)
            .map(|url| {
                let referer = entries
                    .iter()
                    .find(|e| e.url == url)
                    .and_then(|e| e.referer.clone())
                    .or(page_url.clone());
                let settings = settings.clone();
                let core = self.clone();
                async move {
                    if url.starts_with("magnet:") {
                        return LinkCheck { url, online: true, ..Default::default() };
                    }
                    let n = super::capture::NewItem { url: url.clone(), referer, ..Default::default() };
                    match super::jobs::probe(&core, &n, &settings).await {
                        Ok(p) => LinkCheck {
                            url,
                            online: true,
                            file_name: Some(p.file_name),
                            size: p.size,
                            error: None,
                        },
                        Err(e) => LinkCheck { url, online: false, error: Some(e.message), ..Default::default() },
                    }
                }
            })
            .buffer_unordered(6)
            .collect()
            .await
    }

    // ----- watching while downloading ------------------------------------------------------

    /// A link a player can open now: the download turns to "in order" and the server hands
    /// the player what's on disk, asking for the part it waits for.
    pub async fn watch_url(&self, id: &str) -> Result<String> {
        let item = self.item(id).context("download não encontrado")?;
        if item.status != Status::Completed {
            self.set_sequential(&[id.to_string()], true);
        }
        let port = self.stream_server().await?;
        let token = hex::encode(rand_bytes());
        self.0.destino.streams.lock().insert(token.clone(), id.to_string());
        let name = self.watch_name(&item);
        let encoded: String = percent_encoding::utf8_percent_encode(&name, percent_encoding::NON_ALPHANUMERIC).to_string();
        Ok(format!("http://127.0.0.1:{port}/v/{token}/{encoded}"))
    }

    /// The name of the file a player gets (a torrent's biggest file).
    fn watch_name(&self, item: &DownloadItem) -> String {
        if let Some(hash) = self.live_torrent(item)
            && let Some(f) = self.0.torrent.get().and_then(|t| t.largest_file(&hash))
        {
            return Path::new(&f.path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or(f.path);
        }
        if let Some(p) = finished_file(item) {
            return p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        }
        item.file_name.clone()
    }

    async fn stream_server(&self) -> Result<u16> {
        let core = self.clone();
        let port = self
            .0
            .destino
            .server
            .get_or_try_init(|| async move {
                let listener = tokio::net::TcpListener::bind(std::net::SocketAddr::from(([127, 0, 0, 1], 0))).await?;
                let port = listener.local_addr()?.port();
                let app = axum::Router::new()
                    .route("/v/{token}/{*name}", axum::routing::get(serve_watch))
                    .with_state(core);
                tokio::spawn(async move {
                    if let Err(e) = axum::serve(listener, app).await {
                        tracing::error!("watch server stopped: {e}");
                    }
                });
                anyhow::Ok(port)
            })
            .await?;
        Ok(*port)
    }
}

/// Downloads `track` next to the video and joins both into the video's file. Returns its size.
async fn join_audio(core: &Core, item: &DownloadItem, track: &crate::model::AudioTrack) -> Result<u64> {
    use tokio::io::AsyncWriteExt;
    let video = item.path();
    if !video.is_file() {
        bail!("o vídeo não está mais na pasta");
    }
    let audio = video.with_extension("audio.part");
    let joined = video.with_extension(format!(
        "joined.{}",
        video.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_else(|| "mp4".into())
    ));
    // 1. The audio file (small: a few MB).
    let http = reqwest::Client::builder()
        .user_agent(track.user_agent.clone().unwrap_or_else(|| crate::DEFAULT_USER_AGENT.into()))
        .timeout(Duration::from_secs(300))
        .build()?;
    let mut req = http.get(&track.url);
    for (k, v) in &track.headers {
        req = req.header(k.as_str(), v.as_str());
    }
    if let Some(r) = &track.referer {
        req = req.header("Referer", r.as_str());
    }
    if let Some(c) = track.cookies.as_deref().filter(|c| !c.is_empty()) {
        req = req.header("Cookie", c);
    }
    let mut res = req.send().await?.error_for_status().context("o servidor recusou o áudio")?;
    let mut f = tokio::fs::File::create(&audio).await?;
    while let Some(chunk) = res.chunk().await? {
        f.write_all(&chunk).await?;
    }
    f.flush().await?;
    drop(f);
    // 2. ffmpeg joins them without re-encoding.
    if core.0.ffmpeg_path.lock().is_none() {
        core.sync_ffmpeg_path().await;
    }
    let ffmpeg = core.0.ffmpeg_path.lock().clone().unwrap_or_else(|| PathBuf::from("ffmpeg"));
    let mut cmd = tokio::process::Command::new(&ffmpeg);
    cmd.args(["-hide_banner", "-loglevel", "error", "-y", "-i"])
        .arg(&video)
        .arg("-i")
        .arg(&audio)
        .args(["-map", "0:v:0", "-map", "1:a:0", "-c", "copy", "-movflags", "+faststart"])
        .arg(&joined);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    let out = cmd.output().await.context("ffmpeg não abriu")?;
    let _ = tokio::fs::remove_file(&audio).await;
    if !out.status.success() || !joined.is_file() {
        let _ = tokio::fs::remove_file(&joined).await;
        let err = String::from_utf8_lossy(&out.stderr);
        bail!("ffmpeg: {}", err.lines().last().unwrap_or("falhou"));
    }
    tokio::fs::rename(&joined, &video).await?;
    Ok(tokio::fs::metadata(&video).await?.len())
}

fn rand_bytes() -> [u8; 16] {
    let mut b = [0u8; 16];
    let _ = getrandom::fill(&mut b);
    b
}

/// The file a finished download left on disk (a finished torrent's biggest file).
fn finished_file(item: &DownloadItem) -> Option<PathBuf> {
    let p = item.path();
    if p.is_file() {
        return Some(p);
    }
    if p.is_dir() {
        return biggest_in(&p);
    }
    None
}

fn biggest_in(dir: &Path) -> Option<PathBuf> {
    let mut best: Option<(u64, PathBuf)> = None;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).ok()?.flatten() {
            let path = e.path();
            let Ok(meta) = e.metadata() else { continue };
            if meta.is_dir() {
                stack.push(path);
            } else if best.as_ref().is_none_or(|(s, _)| meta.len() > *s) {
                best = Some((meta.len(), path));
            }
        }
    }
    best.map(|(_, p)| p)
}

fn content_type(name: &str) -> &'static str {
    let lower = name.to_lowercase();
    let ext = lower.rsplit('.').next().unwrap_or("");
    match ext {
        "mp4" | "m4v" => "video/mp4",
        "mkv" => "video/x-matroska",
        "webm" => "video/webm",
        "avi" => "video/x-msvideo",
        "mov" => "video/quicktime",
        "ts" => "video/mp2t",
        "mp3" => "audio/mpeg",
        "m4a" => "audio/mp4",
        "flac" => "audio/flac",
        "ogg" | "opus" => "audio/ogg",
        "wav" => "audio/wav",
        _ => "application/octet-stream",
    }
}

/// `bytes=a-b` → `(a, b)` inside `len`.
fn parse_range(header: Option<&str>, len: u64) -> Option<(u64, u64)> {
    let spec = header?.strip_prefix("bytes=")?.split(',').next()?.trim();
    let (a, b) = spec.split_once('-')?;
    if len == 0 {
        return None;
    }
    if a.is_empty() {
        let n: u64 = b.parse().ok()?;
        return Some((len.saturating_sub(n), len - 1));
    }
    let start: u64 = a.parse().ok()?;
    let end = if b.is_empty() { len - 1 } else { b.parse::<u64>().ok()?.min(len - 1) };
    (start <= end).then_some((start, end))
}

type Body = axum::body::Body;

async fn serve_watch(
    axum::extract::State(core): axum::extract::State<Core>,
    axum::extract::Path((token, name)): axum::extract::Path<(String, String)>,
    headers: axum::http::HeaderMap,
) -> axum::response::Response {
    use axum::http::{StatusCode, header};
    use axum::response::IntoResponse;
    let Some(id) = core.0.destino.streams.lock().get(&token).cloned() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Some(item) = core.item(&id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let range = headers.get(header::RANGE).and_then(|v| v.to_str().ok()).map(str::to_string);
    let source = match open_source(&core, &item).await {
        Ok(s) => s,
        Err(e) => {
            tracing::info!("watch: {e:#}");
            return (StatusCode::SERVICE_UNAVAILABLE, "O arquivo ainda não começou a baixar.").into_response();
        }
    };
    let len = source.len();
    let (start, end, partial) = match parse_range(range.as_deref(), len) {
        Some((a, b)) => (a, b, true),
        None => (0, len.saturating_sub(1), false),
    };
    let body = match source.body(start, end).await {
        Ok(b) => b,
        Err(e) => {
            tracing::info!("watch: {e:#}");
            return StatusCode::RANGE_NOT_SATISFIABLE.into_response();
        }
    };
    let mut res = axum::response::Response::new(body);
    *res.status_mut() = if partial { StatusCode::PARTIAL_CONTENT } else { StatusCode::OK };
    let h = res.headers_mut();
    h.insert(header::ACCEPT_RANGES, "bytes".parse().unwrap());
    h.insert(header::CONTENT_TYPE, content_type(&name).parse().unwrap());
    if len > 0 {
        h.insert(header::CONTENT_LENGTH, (end - start + 1).to_string().parse().unwrap());
    }
    if partial {
        h.insert(header::CONTENT_RANGE, format!("bytes {start}-{end}/{len}").parse().unwrap());
    }
    res
}

/// Where a watched file's bytes come from.
enum Source {
    /// An HTTP download still running: its part file, read as it fills.
    Growing { core: Core, id: String, len: u64 },
    /// A torrent in the session: its biggest file, read through the session.
    Torrent { core: Core, hash: String, file: usize, len: u64 },
    /// A file on disk.
    File { path: PathBuf, len: u64 },
}

impl Source {
    fn len(&self) -> u64 {
        match self {
            Source::Growing { len, .. } | Source::Torrent { len, .. } | Source::File { len, .. } => *len,
        }
    }

    async fn body(self, start: u64, end: u64) -> Result<Body> {
        use tokio::io::{AsyncReadExt, AsyncSeekExt};
        let want = end + 1 - start;
        match self {
            Source::File { path, .. } => {
                let mut f = tokio::fs::File::open(&path).await?;
                f.seek(std::io::SeekFrom::Start(start)).await?;
                Ok(Body::from_stream(tokio_util::io::ReaderStream::new(f.take(want))))
            }
            Source::Torrent { core, hash, file, .. } => {
                let engine = core.0.torrent.get().context("no torrent session")?;
                let mut s = engine.stream(&hash, file).await?;
                s.seek(std::io::SeekFrom::Start(start)).await?;
                Ok(Body::from_stream(tokio_util::io::ReaderStream::new(s.take(want))))
            }
            Source::Growing { core, id, .. } => {
                let state = (core, id, start, end + 1, Instant::now());
                let stream = futures_util::stream::unfold(state, |(core, id, pos, stop, mut idle)| async move {
                    if pos >= stop {
                        return None;
                    }
                    loop {
                        let chunk = read_growing(&core, &id, pos, stop).await;
                        match chunk {
                            Ok(Some(bytes)) => {
                                let next = pos + bytes.len() as u64;
                                return Some((Ok::<_, std::io::Error>(bytes), (core, id, next, stop, Instant::now())));
                            }
                            Ok(None) => {
                                if idle.elapsed() > Duration::from_secs(180) {
                                    return None;
                                }
                                tokio::time::sleep(Duration::from_millis(250)).await;
                            }
                            Err(e) => return Some((Err(std::io::Error::other(e.to_string())), (core, id, stop, stop, idle))),
                        }
                        // Keep `idle` alive across waits.
                        idle = idle.min(Instant::now());
                    }
                });
                Ok(Body::from_stream(stream))
            }
        }
    }
}

/// The next bytes at `pos` of a running download, `None` while they aren't on disk yet.
async fn read_growing(core: &Core, id: &str, pos: u64, stop: u64) -> Result<Option<bytes::Bytes>> {
    use tokio::io::{AsyncReadExt, AsyncSeekExt};
    let handle = core.0.state.lock().jobs.get(id).and_then(|j| j.engine_handle());
    let (path, avail) = match handle.as_ref().and_then(|h| h.readable(pos)) {
        Some((path, avail, _)) => (path, avail),
        None => {
            // Not running any more: finished (read the file) or paused (wait).
            let item = core.item(id).context("download não encontrado")?;
            if item.status == Status::Completed {
                let path = finished_file(&item).context("the file is gone")?;
                let len = tokio::fs::metadata(&path).await?.len();
                (path, len.saturating_sub(pos))
            } else {
                return Ok(None);
            }
        }
    };
    if avail == 0 {
        if let Some(h) = handle {
            h.focus(pos);
        }
        return Ok(None);
    }
    let n = avail.min(stop - pos).min(256 * 1024) as usize;
    let mut f = tokio::fs::File::open(&path).await?;
    f.seek(std::io::SeekFrom::Start(pos)).await?;
    let mut buf = vec![0u8; n];
    f.read_exact(&mut buf).await?;
    Ok(Some(bytes::Bytes::from(buf)))
}

async fn open_source(core: &Core, item: &DownloadItem) -> Result<Source> {
    if let Some(hash) = core.live_torrent(item) {
        let engine = core.0.torrent.get().context("no torrent session")?;
        let f = engine.largest_file(&hash).ok_or_else(|| anyhow!("the torrent's files aren't known yet"))?;
        return Ok(Source::Torrent { core: core.clone(), hash, file: f.index, len: f.size });
    }
    if item.status == Status::Completed {
        let path = finished_file(item).context("the file is gone")?;
        let len = tokio::fs::metadata(&path).await?.len();
        return Ok(Source::File { path, len });
    }
    let handle = core.0.state.lock().jobs.get(&item.id).and_then(|j| j.engine_handle());
    let total = handle.as_ref().and_then(|h| h.readable(0)).and_then(|(_, _, t)| t).or(item.size);
    match (handle, total) {
        (Some(_), Some(len)) => Ok(Source::Growing { core: core.clone(), id: item.id.clone(), len }),
        (None, _) => Err(anyhow!("o download não está em andamento")),
        (_, None) => Err(anyhow!("o tamanho do arquivo ainda não é conhecido")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges() {
        assert_eq!(parse_range(Some("bytes=0-"), 100), Some((0, 99)));
        assert_eq!(parse_range(Some("bytes=10-19"), 100), Some((10, 19)));
        assert_eq!(parse_range(Some("bytes=-10"), 100), Some((90, 99)));
        assert_eq!(parse_range(Some("bytes=50-500"), 100), Some((50, 99)));
        assert_eq!(parse_range(Some("bytes=60-50"), 100), None);
        assert_eq!(parse_range(None, 100), None);
    }

    #[test]
    fn players_get_the_right_type() {
        assert_eq!(content_type("Filme.MKV"), "video/x-matroska");
        assert_eq!(content_type("aula.mp4"), "video/mp4");
    }

    async fn core_in(dir: &Path) -> Core {
        let core = Core::start(super::super::CoreOptions { data_dir: dir.join("data"), ipc: false, clipboard: false })
            .await
            .unwrap();
        core.update_settings(&serde_json::json!({
            "downloads": {"defaultDir": dir.join("dl"), "useCategoryFolders": false, "autoStart": false},
            "general": {"showCaptureDialog": false},
            "antivirus": {"enabled": false},
        }))
        .unwrap();
        core
    }

    fn zip_bytes(files: &[(&str, &[u8])], password: &str) -> Vec<u8> {
        use std::io::Write;
        let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (name, data) in files {
            let opts = zip::write::SimpleFileOptions::default().with_aes_encryption(zip::AesMode::Aes256, password);
            w.start_file(*name, opts).unwrap();
            w.write_all(data).unwrap();
        }
        w.finish().unwrap().into_inner()
    }

    async fn get(url: &str, range: &str) -> (String, Vec<u8>) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let rest = url.strip_prefix("http://").unwrap();
        let (host, path) = rest.split_once('/').unwrap();
        let mut s = tokio::net::TcpStream::connect(host).await.unwrap();
        let req = format!("GET /{path} HTTP/1.1\r\nHost: {host}\r\nRange: {range}\r\nConnection: close\r\n\r\n");
        s.write_all(req.as_bytes()).await.unwrap();
        let mut buf = Vec::new();
        s.read_to_end(&mut buf).await.unwrap();
        let at = buf.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        (String::from_utf8_lossy(&buf[..at]).into_owned(), buf[at + 4..].to_vec())
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_finished_zip_unpacks_itself_and_runs_its_finish_action() {
        let server = prism_testserver::TestServer::start(Default::default()).await.unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let core = core_in(tmp.path()).await;
        core.set_archive_passwords(vec!["errada".into(), "segredo".into(), "segredo".into()]).unwrap();
        assert_eq!(core.archive_passwords(), vec!["errada".to_string(), "segredo".to_string()]);
        let data = zip_bytes(&[("aula.txt", b"conteudo"), ("sub/b.txt", b"dois")], "segredo");
        server.put_blob("pacote.zip", data.clone(), "application/zip");
        let dl = tmp.path().join("dl").join("pacote");
        // Next to it, a name with accented letters at the end (it used to break this step, and
        // every download after it stayed "in progress").
        std::fs::create_dir_all(dl.join("PS5 13.20 - Atualização")).unwrap();
        let items = core
            .add_items(
                vec![super::super::capture::NewItem {
                    url: server.url("/blob/pacote.zip"),
                    save_dir: Some(dl.clone()),
                    file_name: Some("pacote.zip".into()),
                    ..Default::default()
                }],
                super::super::capture::StartMode::Later,
            )
            .unwrap();
        let id = items[0].id.clone();
        core.set_finish_action(std::slice::from_ref(&id), Some(PostAction::Sound));
        core.set_sequential(std::slice::from_ref(&id), true);
        assert!(core.item(&id).unwrap().extra.sequential);
        let mut events = core.subscribe();
        core.start_items(std::slice::from_ref(&id));
        let deadline = Instant::now() + Duration::from_secs(20);
        let state = loop {
            let x = core.item(&id).and_then(|i| i.extra.extract);
            if let Some(x) = x.filter(|x| x.state == "done" || x.state == "failed" || x.state == "password") {
                break x;
            }
            assert!(Instant::now() < deadline, "it didn't unpack: {:?}", core.item(&id));
            tokio::time::sleep(Duration::from_millis(100)).await;
        };
        assert_eq!(state.state, "done", "{state:?}");
        assert_eq!(state.files, 2);
        assert_eq!(std::fs::read(dl.join("aula.txt")).unwrap(), b"conteudo");
        assert_eq!(std::fs::read(dl.join("sub").join("b.txt")).unwrap(), b"dois");
        // The finish action ran once (a sound) and was forgotten.
        let mut played = false;
        while let Ok(e) = events.try_recv() {
            played |= matches!(e, CoreEvent::PlaySound { ref kind } if kind == "queue");
        }
        assert!(played);
        assert!(core.item(&id).unwrap().extra.on_complete.is_none());

        // The finished file can be watched: the local server hands it out by ranges.
        let url = core.watch_url(&id).await.unwrap();
        let (head, body) = get(&url, "bytes=0-3").await;
        assert!(head.starts_with("HTTP/1.1 206"), "{head}");
        assert_eq!(body, &data[..4]);
        let (head, body) = get(&url, "bytes=-2").await;
        assert!(head.contains(&format!("bytes {}-{}/{}", data.len() - 2, data.len() - 1, data.len())), "{head}");
        assert_eq!(body, &data[data.len() - 2..]);
        core.shutdown().await;
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_batch_package_gets_its_own_folder_and_queue() {
        let server = prism_testserver::TestServer::start(Default::default()).await.unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let core = core_in(tmp.path()).await;
        let a = server.url("/file/curso.part1.rar?size=1000");
        let b = server.url("/file/curso.part2.rar?size=1000");
        let c = server.url("/file/x.pdf?size=1000");
        let batch = core.open_batch(
            "Links".into(),
            None,
            [&a, &b, &c].into_iter().map(|u| crate::events::BatchEntry { url: u.clone(), ..Default::default() }).collect(),
        );
        let checks = core.check_links(&batch.id, vec![a.clone(), server.url("/status/404")]).await;
        assert!(checks.iter().any(|c| c.url == a && c.online && c.size == Some(1000)));
        assert!(checks.iter().any(|c| c.url.ends_with("/status/404") && !c.online));
        let base = tmp.path().join("dl");
        let items = core
            .confirm_batch(super::super::capture::BatchDecision {
                id: batch.id,
                urls: vec![a.clone(), b.clone(), c.clone()],
                save_dir: Some(base.clone()),
                mode: super::super::capture::StartMode::Later,
                packages: [(a.clone(), "curso".to_string()), (b.clone(), "curso".to_string()), (c.clone(), "x".to_string())].into(),
                package_queues: [("curso".to_string(), "night".to_string())].into(),
                ..Default::default()
            })
            .unwrap();
        // Everything goes straight into the chosen folder; the package still groups and queues.
        let curso: Vec<_> = items.iter().filter(|i| i.extra.package.as_deref() == Some("curso")).collect();
        assert_eq!(curso.len(), 2);
        assert!(curso.iter().all(|i| i.save_dir == base && i.queue_id.as_deref() == Some("night")));
        let x = items.iter().find(|i| i.extra.package.as_deref() == Some("x")).unwrap();
        assert_eq!(x.save_dir, base);
        assert_eq!(x.queue_id, None);

        // With "a folder for each download" on, each package gets its own folder.
        core.update_settings(&serde_json::json!({"downloads": {"folderPerFile": true}})).unwrap();
        let batch = core.open_batch(
            "Links".into(),
            None,
            [&a].into_iter().map(|u| crate::events::BatchEntry { url: u.clone(), ..Default::default() }).collect(),
        );
        let items = core
            .confirm_batch(super::super::capture::BatchDecision {
                id: batch.id,
                urls: vec![a.clone()],
                save_dir: Some(base.clone()),
                mode: super::super::capture::StartMode::Later,
                packages: [(a.clone(), "curso".to_string())].into(),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(items[0].save_dir, base.join("curso"));
        core.shutdown().await;
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_running_download_can_be_watched_from_any_point() {
        let server = prism_testserver::TestServer::start(Default::default()).await.unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let core = core_in(tmp.path()).await;
        let size: u64 = 12 * 1024 * 1024;
        let items = core
            .add_items(
                vec![super::super::capture::NewItem {
                    url: server.url(&format!("/file/aula.mp4?size={size}&seed=7&throttle=64K")),
                    save_dir: Some(tmp.path().join("dl")),
                    ..Default::default()
                }],
                super::super::capture::StartMode::Later,
            )
            .unwrap();
        let id = items[0].id.clone();
        core.start_items(std::slice::from_ref(&id));
        // Wait until it runs and knows its size.
        let deadline = Instant::now() + Duration::from_secs(20);
        while core.0.state.lock().jobs.get(&id).and_then(|j| j.engine_handle()).and_then(|h| h.readable(0)).and_then(|r| r.2).is_none() {
            assert!(Instant::now() < deadline, "it didn't start");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let url = core.watch_url(&id).await.unwrap();
        assert!(core.item(&id).unwrap().extra.sequential, "watching turns on download in order");
        // The start, then a jump near the end (a player seeking): both arrive right.
        let (head, body) = get(&url, "bytes=0-65535").await;
        assert!(head.starts_with("HTTP/1.1 206"), "{head}");
        assert_eq!(body, prism_testserver::content::expected_bytes(7, 0..65536));
        let far = size - 300_000;
        let t0 = Instant::now();
        let (head, body) = tokio::time::timeout(Duration::from_secs(30), get(&url, &format!("bytes={far}-{}", far + 99_999)))
            .await
            .expect("the jump never arrived");
        assert!(head.contains(&format!("bytes {far}-{}/{size}", far + 99_999)), "{head}");
        assert_eq!(body, prism_testserver::content::expected_bytes(7, far..far + 100_000));
        // A player waits seconds, not until the end (64 KB/s per connection here).
        assert!(t0.elapsed() < Duration::from_secs(12), "the jump took {:?}", t0.elapsed());
        // It came from the running download (a connection went there), not after the end.
        assert_ne!(core.item(&id).unwrap().status, Status::Completed);
        core.shutdown().await;
    }

    fn ffmpeg_ok() -> bool {
        std::process::Command::new("ffmpeg").arg("-version").output().is_ok_and(|o| o.status.success())
    }

    fn make(args: &[&str], out: &Path) {
        let ok = std::process::Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-y"])
            .args(args)
            .args(["-movflags", "+frag_keyframe+empty_moov"])
            .arg(out)
            .status()
            .unwrap()
            .success();
        assert!(ok);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn an_instagram_video_gets_its_sound_joined() {
        if !ffmpeg_ok() {
            eprintln!("no ffmpeg here: skipped");
            return;
        }
        let server = prism_testserver::TestServer::start(Default::default()).await.unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("src");
        std::fs::create_dir_all(&src).unwrap();
        make(&["-f", "lavfi", "-i", "testsrc=size=320x240:rate=25", "-t", "2", "-c:v", "libx264", "-pix_fmt", "yuv420p"], &src.join("v.mp4"));
        make(&["-f", "lavfi", "-i", "sine=f=440", "-t", "2", "-c:a", "aac"], &src.join("a.mp4"));
        server.put_blob("v.mp4", std::fs::read(src.join("v.mp4")).unwrap(), "video/mp4");
        server.put_blob("a.mp4", std::fs::read(src.join("a.mp4")).unwrap(), "audio/mp4");
        let core = core_in(tmp.path()).await;
        let items = core
            .add_items(
                vec![super::super::capture::NewItem {
                    url: server.url("/blob/v.mp4"),
                    file_name: Some("Reel.mp4".into()),
                    save_dir: Some(tmp.path().join("dl")),
                    audio_track: Some(crate::model::AudioTrack { url: server.url("/blob/a.mp4"), ..Default::default() }),
                    ..Default::default()
                }],
                super::super::capture::StartMode::Later,
            )
            .unwrap();
        let id = items[0].id.clone();
        core.start_items(std::slice::from_ref(&id));
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            let m = core.item(&id).and_then(|i| i.extra.merge);
            if matches!(m.as_deref(), Some("done" | "failed")) {
                assert_eq!(m.as_deref(), Some("done"));
                break;
            }
            assert!(Instant::now() < deadline, "not joined: {:?}", core.item(&id));
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        let file = core.item(&id).unwrap().path();
        let probe = std::process::Command::new("ffprobe")
            .args(["-v", "error", "-show_entries", "stream=codec_type", "-of", "csv=p=0"])
            .arg(&file)
            .output()
            .unwrap();
        let kinds = String::from_utf8_lossy(&probe.stdout);
        assert!(kinds.contains("video") && kinds.contains("audio"), "{kinds}");
        assert!(!file.with_extension("audio.part").exists());
        core.shutdown().await;
    }

    #[test]
    fn the_whole_file_not_a_slice() {
        let u = "https://scontent.cdninstagram.com/v.mp4?efg=abc&bytestart=0&byteend=999&_nc_ht=x";
        assert_eq!(super::super::capture::whole_file_url(u), "https://scontent.cdninstagram.com/v.mp4?efg=abc&_nc_ht=x");
        assert_eq!(super::super::capture::whole_file_url("https://a.com/b.mp4?x=1"), "https://a.com/b.mp4?x=1");
    }
}
