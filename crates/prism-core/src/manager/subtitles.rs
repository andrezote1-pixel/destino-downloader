//! Destino: subtitles in Brazilian Portuguese.
//!
//! * **Videos** (YouTube and other sites, through yt-dlp): the subtitle in the video's own
//!   language and one in Brazilian Portuguese — the site's, or its automatic translation — go
//!   inside the video.
//! * **Music videos and songs**: no subtitles, only the lyrics, timed to the music, from LRCLIB
//!   (free, no account): `<name>.srt` next to a video, `<name>.lrc` next to an audio file.
//! * **Films and episodes** downloaded as files (links, torrents): a Brazilian Portuguese
//!   subtitle from OpenSubtitles (with the user's own API key) or Podnapisi, saved as
//!   `<name>.pt-BR.srt` next to each video, which players load by themselves.

use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use prism_video::{OutputOptions, SubtitleTrack, VideoInfo};
use regex::Regex;
use serde_json::Value;

use super::Core;
use crate::events::CoreEvent;
use crate::model::{DownloadItem, ItemKind, MusicTag, Status, SubtitleState};
use crate::settings::Settings;

const UA: &str = concat!(
    "DestinoDownloader/",
    env!("CARGO_PKG_VERSION"),
    " (https://github.com/andrezote1-pixel/destino-downloader)"
);

// ----- videos --------------------------------------------------------------------------------

/// Picks a video's subtitles before it downloads: a song gets none (its lyrics come after);
/// anything else gets its own language and Brazilian Portuguese.
pub(crate) fn video_subtitles(
    core: &Core,
    item: &DownloadItem,
    info: &VideoInfo,
    opts: &mut OutputOptions,
    settings: &Settings,
) {
    let s = &settings.subtitles;
    if s.lyrics && is_music(info) {
        opts.sub_langs.clear();
        opts.embed_subtitles = false;
        opts.write_subtitles = false;
        let tag = MusicTag {
            artist: info.artist.clone(),
            track: info.track.clone(),
            title: info.title.clone(),
            duration: info.duration,
        };
        core.with_item(&item.id, |i| i.extra.music = Some(tag));
        return;
    }
    if !s.video {
        return;
    }
    let langs = pick_video_langs(&info.subtitles, info.language.as_deref());
    if langs.is_empty() {
        return;
    }
    opts.sub_langs = langs;
    opts.auto_subtitles = true;
    opts.embed_subtitles = true;
}

/// A song: YouTube's "Music" category (not a long mix), or a site that names artist and track.
pub(crate) fn is_music(info: &VideoInfo) -> bool {
    let short = info.duration.is_none_or(|d| d <= 15.0 * 60.0);
    let category = info.categories.iter().any(|c| c.eq_ignore_ascii_case("music"));
    short && (category || (info.artist.is_some() && info.track.is_some()))
}

/// The subtitle languages for a video: its own language, then Brazilian Portuguese. Each entry
/// is the exact code of a track it has (`en`, `en-orig`, `pt-BR`, `pt`).
pub(crate) fn pick_video_langs(tracks: &[SubtitleTrack], language: Option<&str>) -> Vec<String> {
    let has = |auto: bool, lang: &str| tracks.iter().any(|t| t.auto == auto && t.lang.eq_ignore_ascii_case(lang));
    let manual_like = |base: &str| {
        tracks
            .iter()
            .filter(|t| !t.auto)
            .find(|t| t.lang.eq_ignore_ascii_case(base) || t.lang.to_ascii_lowercase().starts_with(&format!("{}-", base.to_ascii_lowercase())))
            .map(|t| t.lang.clone())
    };
    // The video's language: the site says, or the untranslated automatic track (`xx-orig`).
    let original = language.map(str::to_string).or_else(|| {
        tracks
            .iter()
            .find(|t| t.auto && t.lang.to_ascii_lowercase().ends_with("-orig"))
            .map(|t| t.lang[..t.lang.len() - 5].to_string())
    });
    let mut out: Vec<String> = Vec::new();
    let portuguese_video = original.as_deref().is_some_and(|l| l.to_ascii_lowercase().starts_with("pt"));
    if let Some(orig) = original.as_deref().filter(|_| !portuguese_video) {
        let base = orig.split('-').next().unwrap_or(orig);
        let pick = manual_like(orig)
            .or_else(|| manual_like(base))
            .or_else(|| has(true, &format!("{base}-orig")).then(|| format!("{base}-orig")))
            .or_else(|| has(true, base).then(|| base.to_string()));
        if let Some(p) = pick {
            out.push(p);
        }
    }
    // Brazilian Portuguese: the channel's own first, then the site's translation.
    let pt = ["pt-BR", "pt"]
        .iter()
        .find_map(|l| tracks.iter().find(|t| !t.auto && t.lang.eq_ignore_ascii_case(l)).map(|t| t.lang.clone()))
        .or_else(|| ["pt-BR", "pt"].iter().find(|l| has(true, l)).map(|l| l.to_string()))
        .or_else(|| portuguese_video.then(|| has(true, "pt-orig").then(|| "pt-orig".to_string())).flatten())
        .or_else(|| manual_like("pt"));
    if let Some(p) = pt
        && !out.iter().any(|o| o.eq_ignore_ascii_case(&p))
    {
        out.push(p);
    }
    out
}

// ----- after a download --------------------------------------------------------------------

impl Core {
    /// Looks for the lyrics of a song, or the Brazilian Portuguese subtitle of a film, once it
    /// finished (in the background; the download is already done).
    pub(crate) fn find_subtitles_later(&self, item: &DownloadItem, manual: bool) -> bool {
        let settings = self.settings();
        if item.status != Status::Completed {
            return false;
        }
        if let Some(tag) = item.extra.music.clone() {
            if !manual && !settings.subtitles.lyrics {
                return false;
            }
            let core = self.clone();
            let item = item.clone();
            tokio::spawn(async move { core.lyrics_for(&item, &tag).await });
            return true;
        }
        if !manual && !settings.subtitles.films {
            return false;
        }
        if matches!(item.kind, ItemKind::Video | ItemKind::Hls | ItemKind::Dash) && !manual {
            return false; // a site's video: its subtitles came with it
        }
        let min = if manual { 1 } else { 80 * 1024 * 1024 };
        let videos = film_files(&item.path(), min);
        if videos.is_empty() {
            return false;
        }
        let core = self.clone();
        let item = item.clone();
        tokio::spawn(async move { core.film_subtitles(&item, videos, manual).await });
        true
    }

    fn set_subtitle(&self, id: &str, st: SubtitleState) {
        self.with_item(id, |i| i.extra.subtitle = Some(st));
    }

    async fn lyrics_for(&self, item: &DownloadItem, tag: &MusicTag) {
        self.set_subtitle(&item.id, SubtitleState { state: "searching".into(), kind: "lyrics".into(), ..Default::default() });
        let path = item.path();
        let audio = is_audio(&path);
        let result: Result<Option<PathBuf>> = async {
            let Some(l) = find_lyrics(tag).await? else { return Ok(None) };
            let out = if audio {
                let text = l.synced.clone().or(l.plain.clone()).unwrap_or_default();
                let p = path.with_extension("lrc");
                std::fs::write(&p, text)?;
                p
            } else {
                let Some(synced) = l.synced.as_deref() else { return Ok(None) };
                let srt = lrc_to_srt(synced, tag.duration);
                if srt.is_empty() {
                    return Ok(None);
                }
                let p = path.with_extension("srt");
                std::fs::write(&p, with_bom(&srt))?;
                p
            };
            Ok(Some(out))
        }
        .await;
        let st = match result {
            Ok(Some(p)) => {
                tracing::info!(file = %p.display(), "lyrics saved");
                SubtitleState { state: "done".into(), kind: "lyrics".into(), files: vec![p], source: Some("LRCLIB".into()), error: None }
            }
            Ok(None) => SubtitleState { state: "none".into(), kind: "lyrics".into(), ..Default::default() },
            Err(e) => {
                tracing::info!("lyrics: {e:#}");
                SubtitleState { state: "failed".into(), kind: "lyrics".into(), error: Some(format!("{e:#}")), ..Default::default() }
            }
        };
        self.set_subtitle(&item.id, st);
    }

    async fn film_subtitles(&self, item: &DownloadItem, videos: Vec<PathBuf>, manual: bool) {
        self.set_subtitle(&item.id, SubtitleState { state: "searching".into(), kind: "subtitle".into(), ..Default::default() });
        let s = self.settings().subtitles;
        let os = (!s.opensubtitles_key.trim().is_empty()).then(|| OpenSubtitles {
            key: s.opensubtitles_key.trim().to_string(),
            user: s.opensubtitles_user.trim().to_string(),
            password: self.opensubtitles_password(),
            token: None,
        });
        let mut os = os;
        let mut files = Vec::new();
        let mut source = None;
        let mut error = None;
        for v in videos.iter().take(40) {
            if !manual && has_portuguese_subtitle(v) {
                continue;
            }
            match find_film_subtitle(v, os.as_mut()).await {
                Ok(Some((bytes, from))) => {
                    let out = subtitle_path(v);
                    match std::fs::write(&out, with_bom(&decode_subtitle(&bytes))) {
                        Ok(()) => {
                            tracing::info!(file = %out.display(), from, "subtitle saved");
                            files.push(out);
                            source = Some(from.to_string());
                        }
                        Err(e) => error = Some(e.to_string()),
                    }
                }
                Ok(None) => {}
                Err(e) => {
                    tracing::info!("subtitle for {}: {e:#}", v.display());
                    error = Some(format!("{e:#}"));
                }
            }
        }
        let state = if !files.is_empty() {
            "done"
        } else if os.is_none() {
            "nokey"
        } else if error.is_some() {
            "failed"
        } else {
            "none"
        };
        if state == "done" && files.len() == 1 && manual {
            self.emit(CoreEvent::Notify { title: "Legenda baixada".into(), body: format!("{} ficou ao lado do vídeo.", files[0].file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()) });
        }
        self.set_subtitle(&item.id, SubtitleState { state: state.into(), kind: "subtitle".into(), files, source, error });
    }

    /// Looks for the subtitle (or lyrics) of a finished download now (menu).
    pub fn find_subtitle_now(&self, id: &str) -> Result<()> {
        let item = self.item(id).context("download não encontrado")?;
        if !self.find_subtitles_later(&item, true) {
            bail!("não há vídeo neste download para procurar legenda");
        }
        Ok(())
    }

    /// The saved OpenSubtitles password.
    fn opensubtitles_password(&self) -> String {
        let blob = self.settings().subtitles.opensubtitles_password_blob;
        hex::decode(blob)
            .ok()
            .and_then(|b| crate::platform::unprotect(&b))
            .and_then(|b| String::from_utf8(b).ok())
            .unwrap_or_default()
    }

    /// Saves the OpenSubtitles password, protected for this Windows user (empty: forget it).
    pub fn set_opensubtitles_password(&self, password: &str) -> Result<()> {
        let blob = if password.is_empty() { String::new() } else { hex::encode(crate::platform::protect(password.as_bytes())) };
        self.update_settings(&serde_json::json!({"subtitles": {"opensubtitlesPasswordBlob": blob}}))?;
        Ok(())
    }
}

/// `base?k=v&…` (reqwest here is built without its `query` helper).
fn with_query(base: &str, q: &[(&str, String)]) -> Result<url::Url> {
    Ok(url::Url::parse_with_params(base, q.iter().map(|(k, v)| (*k, v.as_str())))?)
}

fn client() -> Result<reqwest::Client> {
    Ok(reqwest::Client::builder().user_agent(UA).timeout(Duration::from_secs(25)).build()?)
}

fn is_audio(p: &Path) -> bool {
    matches!(
        p.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).as_deref(),
        Some("mp3" | "m4a" | "opus" | "ogg" | "flac" | "wav" | "aac")
    )
}

fn is_video(p: &Path) -> bool {
    matches!(
        p.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).as_deref(),
        Some("mkv" | "mp4" | "avi" | "m4v" | "mov" | "wmv" | "ts" | "m2ts" | "mpg" | "mpeg" | "webm")
    )
}

/// The videos of a finished download (a file, or the files of a torrent's folder).
pub(crate) fn film_files(path: &Path, min_size: u64) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if path.is_file() {
        if is_video(path) && path.metadata().map(|m| m.len()).unwrap_or(0) >= min_size {
            out.push(path.to_path_buf());
        }
        return out;
    }
    let mut stack = vec![path.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            let Ok(m) = e.metadata() else { continue };
            if m.is_dir() {
                stack.push(p);
            } else if is_video(&p) && m.len() >= min_size && !p.to_string_lossy().to_ascii_lowercase().contains("sample") {
                out.push(p);
            }
        }
    }
    out.sort();
    out
}

/// `Filme.2010.1080p.mkv` → `Filme.2010.1080p.pt-BR.srt`.
fn subtitle_path(video: &Path) -> PathBuf {
    let stem = video.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    video.with_file_name(format!("{stem}.pt-BR.srt"))
}

/// A Portuguese subtitle already next to the video (torrents often bring one).
fn has_portuguese_subtitle(video: &Path) -> bool {
    let stem = video.file_stem().map(|s| s.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    let Some(dir) = video.parent() else { return false };
    let Ok(rd) = std::fs::read_dir(dir) else { return false };
    rd.flatten().any(|e| {
        let n = e.file_name().to_string_lossy().to_ascii_lowercase();
        (n.ends_with(".srt") || n.ends_with(".ass") || n.ends_with(".ssa"))
            && n.starts_with(&stem)
            && ["pt", "por", "bra", "ptbr", "pob"].iter().any(|t| n[stem.len()..].split(|c: char| !c.is_ascii_alphanumeric()).any(|w| w == *t || w == "br"))
    })
}

/// Subtitles in Brazil often come in Windows-1252: written as UTF-8 so every player reads them.
fn decode_subtitle(bytes: &[u8]) -> String {
    let b = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    match std::str::from_utf8(b) {
        Ok(s) => s.to_string(),
        Err(_) => encoding_rs::WINDOWS_1252.decode(b).0.into_owned(),
    }
}

fn with_bom(s: &str) -> Vec<u8> {
    let mut v = b"\xEF\xBB\xBF".to_vec();
    v.extend_from_slice(s.as_bytes());
    v
}

// ----- lyrics (LRCLIB) -----------------------------------------------------------------------

#[derive(Debug, Default, Clone)]
pub(crate) struct Lyrics {
    pub synced: Option<String>,
    pub plain: Option<String>,
}

static NOISE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\s*[\(\[][^\)\]]*(official|oficial|video|vídeo|clipe|clip|lyric|letra|audio|áudio|visuali[sz]er|hd|4k|remaster|ao vivo|live|mv)[^\)\]]*[\)\]]").unwrap()
});

/// "Artista - Música (Clipe Oficial)" → ("Artista", "Música").
pub(crate) fn split_title(title: &str) -> (Option<String>, String) {
    let clean = NOISE.replace_all(title, "").replace(['“', '”', '"'], "");
    let clean = clean.trim();
    for sep in [" - ", " – ", " — ", " | "] {
        if let Some((a, t)) = clean.split_once(sep) {
            return (Some(a.trim().to_string()), t.trim().to_string());
        }
    }
    (None, clean.to_string())
}

fn lyrics_of(v: &Value) -> Lyrics {
    let s = |k: &str| v.get(k).and_then(|x| x.as_str()).map(str::to_string).filter(|x| !x.trim().is_empty());
    Lyrics { synced: s("syncedLyrics"), plain: s("plainLyrics") }
}

pub(crate) async fn find_lyrics(tag: &MusicTag) -> Result<Option<Lyrics>> {
    let http = client()?;
    let (title_artist, title_track) = split_title(&tag.title);
    let artist = tag.artist.clone().or(title_artist);
    let track = tag.track.clone().unwrap_or(title_track);
    let close = |v: &Value| match (tag.duration, v.get("duration").and_then(|d| d.as_f64())) {
        (Some(a), Some(b)) => (a - b).abs() <= 6.0,
        _ => true,
    };
    // 1. Exact: artist, track and length.
    if let Some(a) = &artist {
        let mut q = vec![("artist_name", a.clone()), ("track_name", track.clone())];
        if let Some(d) = tag.duration {
            q.push(("duration", format!("{}", d.round() as i64)));
        }
        let r = http.get(with_query("https://lrclib.net/api/get", &q)?).send().await?;
        if r.status().is_success() {
            let v: Value = r.json().await?;
            let l = lyrics_of(&v);
            if l.synced.is_some() || l.plain.is_some() {
                return Ok(Some(l));
            }
        }
    }
    // 2. Search by name: the one timed to this version first.
    let q = match &artist {
        Some(a) => format!("{a} {track}"),
        None => track.clone(),
    };
    let r = http.get(with_query("https://lrclib.net/api/search", &[("q", q)])?).send().await?;
    if !r.status().is_success() {
        bail!("LRCLIB respondeu {}", r.status());
    }
    let list: Vec<Value> = r.json().await?;
    let best = list
        .iter()
        .find(|v| close(v) && lyrics_of(v).synced.is_some())
        .or_else(|| list.iter().find(|v| lyrics_of(v).synced.is_some()))
        .or_else(|| list.iter().find(|v| lyrics_of(v).plain.is_some()));
    Ok(best.map(lyrics_of))
}

static LRC_TIME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[(\d{1,3}):(\d{1,2})(?:[.:](\d{1,3}))?\]").unwrap());

/// Timed lyrics (LRC) as a subtitle: each line until the next one.
pub(crate) fn lrc_to_srt(lrc: &str, duration: Option<f64>) -> String {
    let mut lines: Vec<(f64, String)> = Vec::new();
    for raw in lrc.lines() {
        let times: Vec<f64> = LRC_TIME
            .captures_iter(raw)
            .map(|c| {
                let m: f64 = c[1].parse().unwrap_or(0.0);
                let s: f64 = c[2].parse().unwrap_or(0.0);
                let frac = c.get(3).map(|f| {
                    let t = f.as_str();
                    t.parse::<f64>().unwrap_or(0.0) / 10f64.powi(t.len() as i32)
                });
                m * 60.0 + s + frac.unwrap_or(0.0)
            })
            .collect();
        if times.is_empty() {
            continue;
        }
        let text = LRC_TIME.replace_all(raw, "").trim().to_string();
        for t in times {
            lines.push((t, text.clone()));
        }
    }
    lines.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out = String::new();
    let mut n = 0;
    for (i, (start, text)) in lines.iter().enumerate() {
        if text.is_empty() {
            continue; // a pause: the line before ends here
        }
        let next = lines.get(i + 1).map(|l| l.0);
        let end = next.unwrap_or_else(|| duration.unwrap_or(start + 5.0).min(start + 8.0)).max(start + 0.5);
        n += 1;
        out.push_str(&format!("{n}\n{} --> {}\n{text}\n\n", srt_time(*start), srt_time(end)));
    }
    out
}

fn srt_time(t: f64) -> String {
    let ms = (t.max(0.0) * 1000.0).round() as u64;
    format!("{:02}:{:02}:{:02},{:03}", ms / 3_600_000, ms / 60_000 % 60, ms / 1000 % 60, ms % 1000)
}

// ----- films ---------------------------------------------------------------------------------

/// What a file name says about the film or episode.
#[derive(Debug, Default, Clone, PartialEq)]
pub(crate) struct Guess {
    pub title: String,
    pub year: Option<u32>,
    pub season: Option<u32>,
    pub episode: Option<u32>,
}

static EPISODE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\bS(\d{1,2})[ ._-]?E(\d{1,3})\b|\b(\d{1,2})x(\d{2,3})\b").unwrap());
static YEAR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(19[2-9]\d|20[0-4]\d)\b").unwrap());
static JUNK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(2160p|1080p|720p|480p|4k|uhd|hdr|bluray|blu-ray|brrip|bdrip|web-?dl|webrip|web|hdtv|dvdrip|x264|x265|h\.?264|h\.?265|hevc|aac|dts|ddp?5\.1|dual|dublado|legendado|nacional|complete|remux|proper|repack|extended|imax)\b").unwrap()
});
static BRACKETS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[\[\(\{][^\]\)\}]*[\]\)\}]").unwrap());

pub(crate) fn guess(file: &Path) -> Guess {
    let stem = file.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    // Tags in brackets go, except a year: "1917 (2019) [1080p]" → "1917 2019".
    let name = BRACKETS
        .replace_all(&stem, |c: &regex::Captures| {
            let inner = c[0].trim_matches(|ch: char| "[](){}".contains(ch)).trim();
            if YEAR.is_match(inner) && inner.len() == 4 { format!(" {inner} ") } else { " ".to_string() }
        })
        .replace(['.', '_'], " ");
    let mut cut = name.len();
    let mut g = Guess::default();
    if let Some(c) = EPISODE.captures(&name) {
        let (s, e) = match (c.get(1), c.get(2)) {
            (Some(s), Some(e)) => (s, e),
            _ => (c.get(3).unwrap(), c.get(4).unwrap()),
        };
        g.season = s.as_str().parse().ok();
        g.episode = e.as_str().parse().ok();
        cut = cut.min(c.get(0).unwrap().start());
    }
    // The year after the title (a title can itself be a year: "1917").
    if let Some(m) = YEAR.find_iter(&name).find(|m| m.start() > 0) {
        g.year = m.as_str().parse().ok();
        cut = cut.min(m.start());
    }
    if let Some(m) = JUNK.find(&name) {
        cut = cut.min(m.start());
    }
    g.title = name[..cut].split_whitespace().collect::<Vec<_>>().join(" ").trim_matches(['-', ' ']).to_string();
    if g.title.is_empty() {
        g.title = name.split_whitespace().collect::<Vec<_>>().join(" ");
    }
    g
}

/// OpenSubtitles' file hash: the size plus the 64-bit words of the first and last 64 KB.
pub(crate) fn movie_hash(path: &Path) -> Result<String> {
    const CHUNK: u64 = 64 * 1024;
    let mut f = std::fs::File::open(path)?;
    let size = f.metadata()?.len();
    if size < CHUNK * 2 {
        bail!("arquivo pequeno demais");
    }
    let mut hash = size;
    let mut buf = vec![0u8; CHUNK as usize];
    for at in [0, size - CHUNK] {
        f.seek(SeekFrom::Start(at))?;
        f.read_exact(&mut buf)?;
        for w in buf.chunks_exact(8) {
            hash = hash.wrapping_add(u64::from_le_bytes(w.try_into().unwrap()));
        }
    }
    Ok(format!("{hash:016x}"))
}

/// How much of a subtitle's release name matches the video's file name.
fn release_score(release: &str, file: &str) -> usize {
    let words = |s: &str| -> Vec<String> {
        s.to_ascii_lowercase().split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| w.len() > 1).map(String::from).collect()
    };
    let f = words(file);
    words(release).iter().filter(|w| f.contains(w)).count()
}

struct OpenSubtitles {
    key: String,
    user: String,
    password: String,
    token: Option<String>,
}

impl OpenSubtitles {
    const API: &'static str = "https://api.opensubtitles.com/api/v1";

    async fn login(&mut self, http: &reqwest::Client) -> Option<String> {
        if self.token.is_some() || self.user.is_empty() || self.password.is_empty() {
            return self.token.clone();
        }
        let r = http
            .post(format!("{}/login", Self::API))
            .header("Api-Key", &self.key)
            .json(&serde_json::json!({"username": self.user, "password": self.password}))
            .send()
            .await
            .ok()?;
        let v: Value = r.json().await.ok()?;
        self.token = v.get("token").and_then(|t| t.as_str()).map(String::from);
        if self.token.is_none() {
            tracing::info!("OpenSubtitles: login refused, downloading without it");
            self.user.clear();
        }
        self.token.clone()
    }

    async fn find(&mut self, http: &reqwest::Client, video: &Path, g: &Guess) -> Result<Option<Vec<u8>>> {
        // Parameters in alphabetical order, lower case: the API redirects any other order.
        let mut q: Vec<(&str, String)> = Vec::new();
        if let Some(e) = g.episode {
            q.push(("episode_number", e.to_string()));
        }
        q.push(("languages", "pt-br".into()));
        if let Ok(h) = movie_hash(video) {
            q.push(("moviehash", h));
        }
        q.push(("query", g.title.to_lowercase()));
        if let Some(s) = g.season {
            q.push(("season_number", s.to_string()));
        }
        if let (Some(y), None) = (g.year, g.season) {
            q.push(("year", y.to_string()));
        }
        let r = http.get(with_query(&format!("{}/subtitles", Self::API), &q)?).header("Api-Key", &self.key).send().await?;
        if r.status() == reqwest::StatusCode::UNAUTHORIZED || r.status() == reqwest::StatusCode::FORBIDDEN {
            bail!("a chave da OpenSubtitles foi recusada");
        }
        if !r.status().is_success() {
            bail!("OpenSubtitles respondeu {}", r.status());
        }
        let v: Value = r.json().await?;
        let file = video.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let mut best: Option<(bool, usize, u64, u64)> = None;
        for d in v.get("data").and_then(|d| d.as_array()).into_iter().flatten() {
            let a = &d["attributes"];
            let lang = a.get("language").and_then(|l| l.as_str()).unwrap_or("");
            if !lang.eq_ignore_ascii_case("pt-br") {
                continue;
            }
            let Some(file_id) = a.pointer("/files/0/file_id").and_then(|f| f.as_u64()) else { continue };
            let hash = a.get("moviehash_match").and_then(|m| m.as_bool()).unwrap_or(false);
            let rel = release_score(a.get("release").and_then(|r| r.as_str()).unwrap_or(""), &file);
            let dl = a.get("download_count").and_then(|c| c.as_u64()).unwrap_or(0);
            let key = (hash, rel, dl, file_id);
            if best.is_none_or(|b| (key.0, key.1, key.2) > (b.0, b.1, b.2)) {
                best = Some(key);
            }
        }
        let Some((_, _, _, file_id)) = best else { return Ok(None) };
        let token = self.login(http).await;
        let mut req = http.post(format!("{}/download", Self::API)).header("Api-Key", &self.key).json(&serde_json::json!({"file_id": file_id}));
        if let Some(t) = token {
            req = req.bearer_auth(t);
        }
        let r = req.send().await?;
        let status = r.status();
        let v: Value = r.json().await.unwrap_or(Value::Null);
        let Some(link) = v.get("link").and_then(|l| l.as_str()) else {
            let msg = v.get("message").and_then(|m| m.as_str()).unwrap_or("");
            if status.as_u16() == 406 || msg.to_lowercase().contains("quota") || msg.to_lowercase().contains("limit") {
                bail!("acabou a cota de legendas de hoje na OpenSubtitles");
            }
            bail!("OpenSubtitles não deu o link ({status}) {msg}");
        };
        let bytes = http.get(link).send().await?.error_for_status()?.bytes().await?;
        Ok(Some(bytes.to_vec()))
    }
}

async fn podnapisi(http: &reqwest::Client, video: &Path, g: &Guess) -> Result<Option<Vec<u8>>> {
    let mut q: Vec<(&str, String)> = vec![("keywords", g.title.clone()), ("language", "pt-BR".into())];
    match (g.season, g.episode) {
        (Some(s), Some(e)) => {
            q.push(("seasons", s.to_string()));
            q.push(("episodes", e.to_string()));
            q.push(("movie_type", "tv-series".into()));
        }
        _ => q.push(("movie_type", "movie".into())),
    }
    if let Some(y) = g.year {
        q.push(("year", y.to_string()));
    }
    let r = http
        .get(with_query("https://www.podnapisi.net/subtitles/search/advanced", &q)?)
        .header("Accept", "application/json")
        .send()
        .await?
        .error_for_status()?;
    let v: Value = r.json().await?;
    let file = video.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let best = v
        .get("data")
        .and_then(|d| d.as_array())
        .into_iter()
        .flatten()
        .filter(|d| d.get("language").and_then(|l| l.as_str()).is_some_and(|l| l.eq_ignore_ascii_case("pt-BR")))
        .max_by_key(|d| {
            let rels: Vec<String> = ["releases", "custom_releases"]
                .iter()
                .flat_map(|k| d.get(*k).and_then(|r| r.as_array()).cloned().unwrap_or_default())
                .filter_map(|r| r.as_str().map(String::from))
                .collect();
            rels.iter().map(|r| release_score(r, &file)).max().unwrap_or(0)
        });
    let Some(id) = best.and_then(|b| b.get("id")).and_then(|i| i.as_str()) else { return Ok(None) };
    let zip = http
        .get(format!("https://www.podnapisi.net/subtitles/{id}/download?container=zip"))
        .send()
        .await?
        .error_for_status()?
        .bytes()
        .await?;
    let mut a = zip::ZipArchive::new(std::io::Cursor::new(zip.to_vec()))?;
    for i in 0..a.len() {
        let mut f = a.by_index(i)?;
        if f.name()?.to_ascii_lowercase().ends_with(".srt") {
            let mut b = Vec::new();
            f.read_to_end(&mut b)?;
            return Ok(Some(b));
        }
    }
    Ok(None)
}

async fn find_film_subtitle(video: &Path, os: Option<&mut OpenSubtitles>) -> Result<Option<(Vec<u8>, &'static str)>> {
    let http = client()?;
    let g = guess(video);
    if g.title.is_empty() {
        return Ok(None);
    }
    let mut problem = None;
    if let Some(os) = os {
        match os.find(&http, video, &g).await {
            Ok(Some(b)) => return Ok(Some((b, "OpenSubtitles"))),
            Ok(None) => {}
            Err(e) => problem = Some(e),
        }
    }
    match podnapisi(&http, video, &g).await {
        Ok(Some(b)) => return Ok(Some((b, "Podnapisi"))),
        Ok(None) => {}
        Err(e) => tracing::info!("Podnapisi: {e:#}"),
    }
    match problem {
        Some(e) => Err(e),
        None => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(lang: &str, auto: bool) -> SubtitleTrack {
        SubtitleTrack { lang: lang.into(), name: None, auto, formats: vec![] }
    }

    #[test]
    fn a_video_gets_its_own_language_and_brazilian_portuguese() {
        // English video, only YouTube's automatic tracks: the untranslated one and the translation.
        let t = vec![track("en-orig", true), track("en", true), track("pt", true), track("fr", true)];
        assert_eq!(pick_video_langs(&t, Some("en")), vec!["en-orig", "pt"]);
        // The channel's own subtitles come first.
        let t = vec![track("en", false), track("pt-BR", false), track("en-orig", true), track("pt", true)];
        assert_eq!(pick_video_langs(&t, Some("en")), vec!["en", "pt-BR"]);
        // No language from the site: the `-orig` track says it.
        let t = vec![track("ja-orig", true), track("pt", true)];
        assert_eq!(pick_video_langs(&t, None), vec!["ja-orig", "pt"]);
        // A Brazilian video: one Portuguese subtitle.
        let t = vec![track("pt-orig", true), track("pt", true)];
        assert_eq!(pick_video_langs(&t, Some("pt")), vec!["pt"]);
        // Nothing at all.
        assert!(pick_video_langs(&[], Some("en")).is_empty());
    }

    #[test]
    fn titles_of_music_videos_become_artist_and_song() {
        assert_eq!(split_title("Anitta - Envolver (Official Music Video)"), (Some("Anitta".into()), "Envolver".into()));
        assert_eq!(split_title("Jorge & Mateus – Propaganda [Clipe Oficial]"), (Some("Jorge & Mateus".into()), "Propaganda".into()));
        assert_eq!(split_title("Imagine"), (None, "Imagine".into()));
    }

    #[test]
    fn timed_lyrics_become_a_subtitle() {
        let lrc = "[ar:Someone]\n[00:12.50]Primeira linha\n[00:15.00]Segunda linha\n[00:18.20]\n[00:20.00][01:00.00]Refrão\n";
        let srt = lrc_to_srt(lrc, Some(65.0));
        assert!(srt.starts_with("1\n00:00:12,500 --> 00:00:15,000\nPrimeira linha\n"), "{srt}");
        assert!(srt.contains("2\n00:00:15,000 --> 00:00:18,200\nSegunda linha"), "{srt}");
        assert!(srt.contains("3\n00:00:20,000 --> 00:01:00,000\nRefrão"), "{srt}");
        assert!(srt.contains("4\n00:01:00,000 --> 00:01:05,000\nRefrão"), "{srt}");
    }

    #[test]
    fn file_names_say_the_film_or_episode() {
        let g = guess(Path::new("Oppenheimer.2023.1080p.BluRay.x264-GROUP.mkv"));
        assert_eq!((g.title.as_str(), g.year, g.season), ("Oppenheimer", Some(2023), None));
        let g = guess(Path::new("The.Last.of.Us.S01E03.720p.WEB-DL.mkv"));
        assert_eq!((g.title.as_str(), g.season, g.episode), ("The Last of Us", Some(1), Some(3)));
        let g = guess(Path::new("1917 (2019) [1080p] Dublado.mp4"));
        assert_eq!((g.title.as_str(), g.year), ("1917", Some(2019)));
        let g = guess(Path::new("Breaking Bad 2x05.avi"));
        assert_eq!((g.title.as_str(), g.season, g.episode), ("Breaking Bad", Some(2), Some(5)));
    }

    #[test]
    fn the_movie_hash_is_opensubtitles_one() {
        // A file of 131072 zero bytes hashes to its size.
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.mkv");
        std::fs::write(&p, vec![0u8; 131_072]).unwrap();
        assert_eq!(movie_hash(&p).unwrap(), format!("{:016x}", 131_072u64));
        // Bytes count as little-endian 64-bit words.
        let mut b = vec![0u8; 131_072];
        b[0] = 1;
        b[131_071] = 1; // the top byte of the last word
        std::fs::write(&p, b).unwrap();
        assert_eq!(movie_hash(&p).unwrap(), format!("{:016x}", 131_072u64 + 1 + (1u64 << 56)));
    }

    #[test]
    fn a_portuguese_subtitle_already_there_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let v = dir.path().join("Filme.2020.mkv");
        std::fs::write(&v, b"x").unwrap();
        assert!(!has_portuguese_subtitle(&v));
        std::fs::write(dir.path().join("Filme.2020.eng.srt"), b"x").unwrap();
        assert!(!has_portuguese_subtitle(&v));
        std::fs::write(dir.path().join("Filme.2020.pt-BR.srt"), b"x").unwrap();
        assert!(has_portuguese_subtitle(&v));
        assert_eq!(subtitle_path(&v), dir.path().join("Filme.2020.pt-BR.srt"));
    }

    #[test]
    fn subtitles_in_windows_1252_become_utf8() {
        assert_eq!(decode_subtitle(b"Ol\xe1, voc\xea"), "Olá, você");
        assert_eq!(decode_subtitle("já".as_bytes()), "já");
    }
}
