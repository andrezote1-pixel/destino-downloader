//! Destino: songs come out like an album's — cover, artist, title, album, year, track and genre
//! from a free music catalogue (iTunes, then Deezer), and the file named "Artist - Title".
//! Lyrics only when asked for ("Include the lyrics"). When the catalogue doesn't know the song
//! for sure, the file stays exactly as it came.

use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use serde_json::Value;

use super::Core;
use super::subtitles::{Lyrics, find_lyrics, lrc_to_srt, split_title};
use crate::model::{DownloadItem, MusicTag, SubtitleState, TagState};

const UA: &str = concat!(
    "DestinoDownloader/",
    env!("CARGO_PKG_VERSION"),
    " (https://github.com/andrezote1-pixel/destino-downloader)"
);

/// What the catalogue says about a song.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct SongInfo {
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub year: Option<String>,
    pub track: Option<u32>,
    pub track_count: Option<u32>,
    pub disc: Option<u32>,
    pub genre: Option<String>,
    pub cover: Option<String>,
    pub duration: Option<f64>,
    pub source: &'static str,
    /// Deezer: the album to read the year, genre and track number from.
    pub album_id: Option<u64>,
}

/// What a video says about the song in it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Query {
    pub artist: Option<String>,
    pub title: String,
    pub duration: Option<f64>,
    /// Other names the artist may go by (the channel).
    pub hints: Vec<String>,
}

pub(crate) fn query_of(tag: &MusicTag) -> Query {
    let (title_artist, title_track) = split_title(&tag.title);
    let channel = tag.channel.as_deref().map(clean_channel).filter(|c| !c.is_empty());
    Query {
        artist: tag.artist.clone().or(title_artist).or(channel.clone()),
        title: tag.track.clone().unwrap_or(title_track),
        duration: tag.duration,
        hints: channel.into_iter().collect(),
    }
}

/// "AnittaVEVO" → "Anitta"; "Jorge e Mateus - Topic" → "Jorge e Mateus".
fn clean_channel(c: &str) -> String {
    let mut s = c.trim().to_string();
    for suffix in [" - Topic", " - Tema", "VEVO", " Oficial", " Official", " Music", " Channel"] {
        if s.to_lowercase().ends_with(&suffix.to_lowercase()) {
            s.truncate(s.len() - suffix.len());
        }
    }
    s.trim().to_string()
}

/// Lower case, no accents, no "(Ao Vivo)", no "feat. …", only letters and digits.
pub(crate) fn normalize(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut depth = 0;
    for ch in s.chars() {
        match ch {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = (depth - 1).max(0),
            _ if depth > 0 => {}
            _ => out.push(fold(ch)),
        }
    }
    let lower = out.to_lowercase();
    let cut = [" feat. ", " feat ", " ft. ", " ft ", " part. ", " participação "]
        .iter()
        .filter_map(|m| lower.find(m))
        .min()
        .unwrap_or(lower.len());
    lower[..cut]
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn fold(c: char) -> char {
    match c {
        'á' | 'à' | 'â' | 'ã' | 'ä' | 'Á' | 'À' | 'Â' | 'Ã' | 'Ä' => 'a',
        'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' | 'Ê' | 'Ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' | 'Í' | 'Ì' | 'Î' | 'Ï' => 'i',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' | 'Ó' | 'Ò' | 'Ô' | 'Õ' | 'Ö' => 'o',
        'ú' | 'ù' | 'û' | 'ü' | 'Ú' | 'Ù' | 'Û' | 'Ü' => 'u',
        'ç' | 'Ç' => 'c',
        'ñ' | 'Ñ' => 'n',
        '&' => ' ',
        c => c,
    }
}

/// How much two names agree (0–1): the share of the shorter one's words found in the other.
fn similarity(a: &str, b: &str) -> f64 {
    let (a, b) = (normalize(a), normalize(b));
    let wa: Vec<&str> = a.split_whitespace().filter(|w| *w != "e" && *w != "and").collect();
    let wb: Vec<&str> = b.split_whitespace().filter(|w| *w != "e" && *w != "and").collect();
    if wa.is_empty() || wb.is_empty() {
        return 0.0;
    }
    let (short, long) = if wa.len() <= wb.len() { (&wa, &wb) } else { (&wb, &wa) };
    short.iter().filter(|w| long.contains(w)).count() as f64 / short.len() as f64
}

/// The candidate that is this song, if one is sure enough.
pub(crate) fn best_match(q: &Query, candidates: &[SongInfo]) -> Option<SongInfo> {
    let unwanted = |s: &SongInfo| {
        let t = normalize(&format!("{} {}", s.title, s.album.clone().unwrap_or_default()));
        ["karaoke", "instrumental", "playback", "cover", "tribute", "8 bit"]
            .iter()
            .any(|w| t.contains(w) && !normalize(&q.title).contains(w))
    };
    let mut best: Option<(f64, &SongInfo)> = None;
    for s in candidates.iter().filter(|s| !unwanted(s)) {
        let title = similarity(&q.title, &s.title);
        if title < 0.8 {
            continue;
        }
        let artist = std::iter::once(q.artist.clone().unwrap_or_default())
            .chain(q.hints.iter().cloned())
            .map(|a| similarity(&a, &s.artist).max(similarity(&s.artist, &a)))
            .fold(0.0, f64::max);
        if artist < 0.5 {
            continue;
        }
        // A music video often has an intro: a minute apart is another version.
        let time = match (q.duration, s.duration) {
            (Some(a), Some(b)) => {
                let d = (a - b).abs();
                if d > 60.0 {
                    continue;
                }
                1.0 - d / 60.0
            }
            _ => 0.5,
        };
        let score = title * 2.0 + artist + time;
        if best.is_none_or(|(b, _)| score > b) {
            best = Some((score, s));
        }
    }
    best.map(|(_, s)| s.clone())
}

fn client() -> Result<reqwest::Client> {
    Ok(reqwest::Client::builder().user_agent(UA).timeout(Duration::from_secs(20)).build()?)
}

fn url_with(base: &str, q: &[(&str, &str)]) -> Result<url::Url> {
    Ok(url::Url::parse_with_params(base, q)?)
}

fn search_term(q: &Query) -> String {
    match &q.artist {
        Some(a) => format!("{a} {}", q.title),
        None => q.title.clone(),
    }
}

async fn itunes(http: &reqwest::Client, q: &Query) -> Result<Vec<SongInfo>> {
    let term = search_term(q);
    let u = url_with(
        "https://itunes.apple.com/search",
        &[("term", &term), ("media", "music"), ("entity", "song"), ("limit", "15"), ("country", "BR")],
    )?;
    let v: Value = http.get(u).send().await?.error_for_status()?.json().await?;
    let s = |x: &Value, k: &str| x.get(k).and_then(|v| v.as_str()).map(String::from);
    let n = |x: &Value, k: &str| x.get(k).and_then(|v| v.as_u64()).map(|n| n as u32);
    Ok(v.get("results")
        .and_then(|r| r.as_array())
        .into_iter()
        .flatten()
        .filter_map(|x| {
            Some(SongInfo {
                title: s(x, "trackName")?,
                artist: s(x, "artistName")?,
                album: s(x, "collectionName"),
                year: s(x, "releaseDate").map(|d| d.chars().take(4).collect()),
                track: n(x, "trackNumber"),
                track_count: n(x, "trackCount"),
                disc: n(x, "discNumber"),
                genre: s(x, "primaryGenreName"),
                // The 100×100 address names its size: ask for a big one.
                cover: s(x, "artworkUrl100").map(|a| a.replace("100x100bb", "1200x1200bb")),
                duration: x.get("trackTimeMillis").and_then(|v| v.as_f64()).map(|ms| ms / 1000.0),
                source: "iTunes",
                album_id: None,
            })
        })
        .collect())
}

async fn deezer(http: &reqwest::Client, q: &Query) -> Result<Vec<SongInfo>> {
    let term = search_term(q);
    let u = url_with("https://api.deezer.com/search", &[("q", &term), ("limit", "15")])?;
    let v: Value = http.get(u).send().await?.error_for_status()?.json().await?;
    Ok(v.get("data")
        .and_then(|r| r.as_array())
        .into_iter()
        .flatten()
        .filter_map(|x| {
            Some(SongInfo {
                title: x.get("title")?.as_str()?.to_string(),
                artist: x.pointer("/artist/name")?.as_str()?.to_string(),
                album: x.pointer("/album/title").and_then(|v| v.as_str()).map(String::from),
                cover: x.pointer("/album/cover_xl").and_then(|v| v.as_str()).map(String::from),
                duration: x.get("duration").and_then(|v| v.as_f64()),
                // Year, genre and track number come from the album (fetched for the chosen one).
                album_id: x.pointer("/album/id").and_then(|v| v.as_u64()),
                source: "Deezer",
                ..Default::default()
            })
        })
        .collect())
}

/// Deezer's search leaves out the year, genre and track number: they are on the album.
async fn deezer_album(http: &reqwest::Client, mut s: SongInfo) -> SongInfo {
    let Some(id) = s.album_id else { return s };
    let Ok(r) = http.get(format!("https://api.deezer.com/album/{id}")).send().await else { return s };
    let Ok(v) = r.json::<Value>().await else { return s };
    s.year = v.get("release_date").and_then(|d| d.as_str()).map(|d| d.chars().take(4).collect());
    s.genre = v.pointer("/genres/data/0/name").and_then(|g| g.as_str()).map(String::from);
    s.track_count = v.get("nb_tracks").and_then(|n| n.as_u64()).map(|n| n as u32);
    let norm = normalize(&s.title);
    s.track = v
        .pointer("/tracks/data")
        .and_then(|t| t.as_array())
        .and_then(|t| t.iter().position(|x| x.get("title").and_then(|n| n.as_str()).is_some_and(|n| normalize(n) == norm)))
        .map(|i| i as u32 + 1);
    s
}

/// The song in the catalogues: iTunes first (it has everything), then Deezer.
pub(crate) async fn find_song(q: &Query) -> Result<Option<SongInfo>> {
    let http = client()?;
    match itunes(&http, q).await {
        Ok(list) => {
            if let Some(s) = best_match(q, &list) {
                return Ok(Some(s));
            }
        }
        Err(e) => tracing::info!("iTunes: {e:#}"),
    }
    let list = deezer(&http, q).await?;
    match best_match(q, &list) {
        Some(s) => Ok(Some(deezer_album(&http, s).await)),
        None => Ok(None),
    }
}

/// `Anitta - Envolver.mp3`, without characters Windows refuses.
fn song_file_name(s: &SongInfo, ext: &str) -> String {
    let name = format!("{} - {}", s.artist, s.title);
    let clean: String = name.chars().map(|c| if "<>:\"/\\|?*".contains(c) || c.is_control() { ' ' } else { c }).collect();
    let clean = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    format!("{}.{ext}", clean.trim_end_matches(['.', ' ']))
}

fn free_path(dir: &Path, name: &str) -> PathBuf {
    let p = dir.join(name);
    if !p.exists() {
        return p;
    }
    let (stem, ext) = name.rsplit_once('.').unwrap_or((name, ""));
    (2..1000).map(|i| dir.join(format!("{stem} ({i}).{ext}"))).find(|p| !p.exists()).unwrap_or(p)
}

/// The lyrics as plain text (to keep inside the file).
fn plain_lyrics(l: &Lyrics) -> Option<String> {
    if let Some(p) = &l.plain {
        return Some(p.clone());
    }
    let re = regex::Regex::new(r"\[[^\]]*\]").ok()?;
    l.synced.as_ref().map(|s| s.lines().map(|line| re.replace_all(line, "").trim().to_string()).collect::<Vec<_>>().join("\n"))
}

fn ext_of(p: &Path) -> String {
    p.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default()
}

/// Writes the details (and cover, and lyrics) into the file with ffmpeg, without re-encoding.
async fn write_tags(core: &Core, file: &Path, song: Option<&SongInfo>, cover: Option<&Path>, lyrics: Option<&str>) -> Result<()> {
    if core.0.ffmpeg_path.lock().is_none() {
        core.sync_ffmpeg_path().await;
    }
    let ffmpeg = core.0.ffmpeg_path.lock().clone().unwrap_or_else(|| PathBuf::from("ffmpeg"));
    let ext = ext_of(file);
    // Formats ffmpeg can put a picture into.
    let cover = cover.filter(|_| matches!(ext.as_str(), "mp3" | "m4a" | "flac"));
    let out = file.with_extension(format!("tagging.{ext}"));
    let mut cmd = tokio::process::Command::new(&ffmpeg);
    cmd.args(["-hide_banner", "-loglevel", "error", "-y", "-i"]).arg(file);
    if let Some(c) = cover {
        cmd.arg("-i").arg(c);
        // The song, and the album cover in place of the video's frame.
        cmd.args(["-map", "0:a", "-map", "1:0"]);
    } else {
        cmd.args(["-map", "0"]);
    }
    cmd.args(["-c", "copy", "-map_metadata", "0"]);
    if ext == "mp3" {
        cmd.args(["-id3v2_version", "3"]);
    }
    let mut meta = |k: &str, v: &str| {
        cmd.arg("-metadata").arg(format!("{k}={v}"));
    };
    if let Some(s) = song {
        meta("title", &s.title);
        meta("artist", &s.artist);
        meta("album_artist", &s.artist);
        if let Some(a) = &s.album {
            meta("album", a);
        }
        if let Some(y) = &s.year {
            meta("date", y);
        }
        if let Some(t) = s.track {
            let n = s.track_count.map(|c| format!("{t}/{c}")).unwrap_or_else(|| t.to_string());
            meta("track", &n);
        }
        if let Some(d) = s.disc {
            meta("disc", &d.to_string());
        }
        if let Some(g) = &s.genre {
            meta("genre", g);
        }
        // The video's address and description don't describe the song.
        meta("comment", "");
        meta("description", "");
        meta("synopsis", "");
        meta("purl", "");
    }
    if let Some(l) = lyrics {
        meta("lyrics", l);
    }
    if cover.is_some() {
        cmd.args(["-metadata:s:v", "title=Album cover", "-metadata:s:v", "comment=Cover (front)", "-disposition:v:0", "attached_pic"]);
    }
    cmd.arg(&out);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    let res = cmd.output().await.context("ffmpeg não abriu")?;
    if !res.status.success() || !out.is_file() {
        let _ = tokio::fs::remove_file(&out).await;
        bail!("ffmpeg: {}", String::from_utf8_lossy(&res.stderr).lines().last().unwrap_or("falhou"));
    }
    tokio::fs::rename(&out, file).await?;
    Ok(())
}

impl Core {
    /// After a song downloads: its cover and details (always, when the catalogue knows it for
    /// sure), its lyrics (when asked for), and the name "Artist - Title".
    pub(crate) async fn music_finish(&self, item: &DownloadItem, tag: &MusicTag, want_lyrics: bool) {
        let settings = self.settings().subtitles;
        let file = item.path();
        if !file.is_file() {
            return;
        }
        let q = query_of(tag);
        // 1. The song in the catalogue.
        let mut song = None;
        if settings.music_tags {
            self.with_item(&item.id, |i| i.extra.tags = Some(TagState { state: "searching".into(), ..Default::default() }));
            let st = match find_song(&q).await {
                Ok(Some(s)) => {
                    song = Some(s.clone());
                    TagState {
                        state: "done".into(),
                        source: Some(s.source.into()),
                        artist: Some(s.artist.clone()),
                        title: Some(s.title.clone()),
                        album: s.album.clone(),
                        year: s.year.clone(),
                        error: None,
                    }
                }
                Ok(None) => TagState { state: "none".into(), ..Default::default() },
                Err(e) => TagState { state: "failed".into(), error: Some(format!("{e:#}")), ..Default::default() },
            };
            self.with_item(&item.id, |i| i.extra.tags = Some(st));
        }
        // 2. The lyrics, looked up by the catalogue's names when there are.
        let mut lyrics = None;
        if want_lyrics {
            self.with_item(&item.id, |i| {
                i.extra.subtitle = Some(SubtitleState { state: "searching".into(), kind: "lyrics".into(), ..Default::default() })
            });
            let look = match &song {
                Some(s) => MusicTag { artist: Some(s.artist.clone()), track: Some(s.title.clone()), duration: s.duration.or(tag.duration), ..tag.clone() },
                None => tag.clone(),
            };
            lyrics = find_lyrics(&look).await.ok().flatten();
        }
        // 3. Into the file (nothing to write: the file stays as it came).
        let audio = matches!(ext_of(&file).as_str(), "mp3" | "m4a" | "aac" | "flac" | "opus" | "ogg" | "wav");
        let embed_lyrics = lyrics.as_ref().filter(|_| audio).and_then(plain_lyrics);
        let mut final_path = file.clone();
        if song.is_some() || embed_lyrics.is_some() {
            let cover = match song.as_ref().and_then(|s| s.cover.clone()) {
                Some(u) if audio => download_cover(&u, &file).await.ok(),
                _ => None,
            };
            let r = write_tags(self, &file, song.as_ref(), cover.as_deref(), embed_lyrics.as_deref()).await;
            if let Some(c) = &cover {
                let _ = tokio::fs::remove_file(c).await;
            }
            if let Err(e) = r {
                tracing::warn!("tagging the song failed: {e:#}");
                self.with_item(&item.id, |i| {
                    if let Some(t) = i.extra.tags.as_mut() {
                        t.state = "failed".into();
                        t.error = Some(format!("{e:#}"));
                    }
                });
                song = None;
            }
            // "Artist - Title.mp3".
            if let Some(s) = &song {
                let name = song_file_name(s, &ext_of(&file));
                if name != item.file_name {
                    let target = free_path(file.parent().unwrap_or(Path::new(".")), &name);
                    if tokio::fs::rename(&file, &target).await.is_ok() {
                        final_path = target.clone();
                        let new_name = target.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or(name);
                        self.with_item(&item.id, |i| i.file_name = new_name);
                    }
                }
            }
            if let Ok(m) = tokio::fs::metadata(&final_path).await {
                let len = m.len();
                self.with_item(&item.id, |i| {
                    i.size = Some(len);
                    i.downloaded = len;
                });
            }
            tracing::info!(file = %final_path.display(), found = song.is_some(), "song details written");
        }
        // 4. The lyrics next to the file too (.lrc for music players, .srt for a video).
        if want_lyrics {
            let st = match lyrics {
                Some(l) => {
                    let out = if audio {
                        let p = final_path.with_extension("lrc");
                        std::fs::write(&p, l.synced.clone().or(l.plain.clone()).unwrap_or_default()).ok().map(|_| p)
                    } else {
                        l.synced.as_deref().map(|s| lrc_to_srt(s, tag.duration)).filter(|s| !s.is_empty()).and_then(|srt| {
                            let p = final_path.with_extension("srt");
                            let mut b = b"\xEF\xBB\xBF".to_vec();
                            b.extend_from_slice(srt.as_bytes());
                            std::fs::write(&p, b).ok().map(|_| p)
                        })
                    };
                    SubtitleState { state: "done".into(), kind: "lyrics".into(), files: out.into_iter().collect(), source: Some("LRCLIB".into()), error: None, progress: None }
                }
                None => SubtitleState { state: "none".into(), kind: "lyrics".into(), ..Default::default() },
            };
            self.with_item(&item.id, |i| i.extra.subtitle = Some(st));
        }
    }
}

async fn download_cover(url: &str, next_to: &Path) -> Result<PathBuf> {
    let bytes = client()?.get(url).send().await?.error_for_status()?.bytes().await?;
    if bytes.len() < 1000 {
        bail!("capa vazia");
    }
    let p = next_to.with_extension("cover.jpg");
    tokio::fs::write(&p, &bytes).await?;
    Ok(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(title: &str, artist: &str, secs: f64) -> SongInfo {
        SongInfo { title: title.into(), artist: artist.into(), duration: Some(secs), source: "iTunes", ..Default::default() }
    }

    #[test]
    fn names_compare_without_accents_versions_or_guests() {
        assert_eq!(normalize("Propaganda (Ao Vivo)"), "propaganda");
        assert_eq!(normalize("Coração Cachorro feat. Ávine"), "coracao cachorro");
        assert_eq!(normalize("Jorge & Mateus"), "jorge mateus");
        assert!((similarity("Jorge e Mateus", "Jorge & Mateus") - 1.0).abs() < 1e-9);
    }

    #[test]
    fn the_video_title_and_channel_say_the_song() {
        let tag = MusicTag { title: "Anitta - Envolver (Official Music Video)".into(), duration: Some(210.0), channel: Some("AnittaVEVO".into()), ..Default::default() };
        let q = query_of(&tag);
        assert_eq!(q.artist.as_deref(), Some("Anitta"));
        assert_eq!(q.title, "Envolver");
        assert_eq!(q.hints, vec!["Anitta".to_string()]);
        // Only the song's name: the channel is the artist.
        let tag = MusicTag { title: "Propaganda".into(), channel: Some("Jorge e Mateus - Topic".into()), ..Default::default() };
        assert_eq!(query_of(&tag).artist.as_deref(), Some("Jorge e Mateus"));
    }

    #[test]
    fn only_the_same_song_is_taken() {
        let q = Query { artist: Some("Jorge & Mateus".into()), title: "Propaganda".into(), duration: Some(150.0), hints: vec![] };
        let list = vec![
            song("Propaganda (Karaoke Version)", "Hit Masters", 142.0),
            song("Outra Música", "Jorge & Mateus", 150.0),
            song("Propaganda (Ao Vivo)", "Jorge & Mateus", 142.0),
            song("Propaganda", "Outro Artista", 150.0),
        ];
        let m = best_match(&q, &list).unwrap();
        assert_eq!((m.title.as_str(), m.artist.as_str()), ("Propaganda (Ao Vivo)", "Jorge & Mateus"));
        // Another version, minutes longer: not this one.
        assert!(best_match(&q, &[song("Propaganda", "Jorge & Mateus", 400.0)]).is_none());
        // Nobody the right artist: the file stays as it came.
        assert!(best_match(&q, &[song("Propaganda", "Outro Artista", 150.0)]).is_none());
    }

    #[test]
    fn the_file_is_named_artist_and_title() {
        let s = song("Envolver", "Anitta", 193.0);
        assert_eq!(song_file_name(&s, "mp3"), "Anitta - Envolver.mp3");
        let s = song("AC/DC: Live?", "Artist", 1.0);
        assert_eq!(song_file_name(&s, "m4a"), "Artist - AC DC Live.m4a");
    }

    fn ffmpeg_ok() -> bool {
        std::process::Command::new("ffmpeg").arg("-version").output().is_ok_and(|o| o.status.success())
    }

    fn run(args: &[&str]) {
        assert!(std::process::Command::new("ffmpeg").args(["-hide_banner", "-loglevel", "error", "-y"]).args(args).status().unwrap().success());
    }

    fn tags_of(p: &Path) -> String {
        let o = std::process::Command::new("ffprobe")
            .args(["-v", "error", "-show_entries", "format_tags:stream=codec_type,width:stream_disposition=attached_pic", "-of", "compact"])
            .arg(p)
            .output()
            .unwrap();
        String::from_utf8_lossy(&o.stdout).into_owned()
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_song_gets_the_album_cover_details_and_lyrics() {
        if !ffmpeg_ok() {
            eprintln!("no ffmpeg here: skipped");
            return;
        }
        let tmp = tempfile::tempdir().unwrap();
        let d = tmp.path();
        // As yt-dlp leaves it: the video's 16:9 frame as cover, the video's title and channel.
        run(&["-f", "lavfi", "-i", "color=c=blue:s=640x360", "-frames:v", "1", d.join("thumb.jpg").to_str().unwrap()]);
        run(&["-f", "lavfi", "-i", "sine=f=440", "-t", "2", "-c:a", "libmp3lame", d.join("raw.mp3").to_str().unwrap()]);
        let song_file = d.join("Anitta - Envolver (Official Music Video).mp3");
        run(&[
            "-i", d.join("raw.mp3").to_str().unwrap(), "-i", d.join("thumb.jpg").to_str().unwrap(),
            "-map", "0:a", "-map", "1:0", "-c", "copy", "-id3v2_version", "3",
            "-metadata", "title=Anitta - Envolver (Official Music Video)", "-metadata", "artist=AnittaVEVO",
            "-metadata", "comment=https://www.youtube.com/watch?v=x",
            "-disposition:v:0", "attached_pic", song_file.to_str().unwrap(),
        ]);
        run(&["-f", "lavfi", "-i", "color=c=red:s=1200x1200", "-frames:v", "1", d.join("cover.jpg").to_str().unwrap()]);
        let core = Core::start(super::super::CoreOptions { data_dir: d.join("data"), ipc: false, clipboard: false }).await.unwrap();
        let s = SongInfo {
            title: "Envolver".into(),
            artist: "Anitta".into(),
            album: Some("Versions of Me".into()),
            year: Some("2022".into()),
            track: Some(3),
            track_count: Some(15),
            genre: Some("Pop".into()),
            source: "iTunes",
            ..Default::default()
        };
        write_tags(&core, &song_file, Some(&s), Some(&d.join("cover.jpg")), Some("Dime cómo hacemos\nSi tú me deseas")).await.unwrap();
        let t = tags_of(&song_file);
        for want in ["tag:title=Envolver", "tag:artist=Anitta", "tag:album=Versions of Me", "tag:date=2022", "tag:track=3/15", "tag:genre=Pop", "tag:lyrics=Dime"] {
            assert!(t.contains(want), "{want} missing in {t}");
        }
        // The album's square cover replaced the video's frame, and the video's address is gone.
        assert!(t.contains("width=1200"), "{t}");
        assert!(!t.contains("width=640"), "{t}");
        assert!(!t.contains("youtube.com"), "{t}");
        assert!(!song_file.with_extension("tagging.mp3").exists());
        core.shutdown().await;
    }
}
