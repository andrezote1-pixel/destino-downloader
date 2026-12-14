//! Destino: subtitles and transcripts made by AI inside the program ([`crate::transcribe`]).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::time::Duration;

use anyhow::{Context, Result, bail};

use super::Core;
use crate::events::CoreEvent;
use crate::model::{DownloadItem, ItemKind, Status, SubtitleState};
use crate::transcribe;

/// One at a time: a transcription uses every core of the processor.
static ONE_AT_A_TIME: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Longer recordings aren't done by themselves (the menu still does them).
const AUTO_MAX: Duration = Duration::from_secs(3 * 3600);

const MEDIA: &[&str] = &[
    "mp4", "mkv", "webm", "mov", "avi", "wmv", "flv", "m4v", "ts", "mpg", "mpeg", "3gp", "mp3", "m4a", "aac", "ogg", "opus", "wav", "flac", "wma",
];

/// What to make: a subtitle next to the video, or the text of what is said.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Output {
    Subtitle,
    Text,
}

impl Core {
    /// After a site's video: when it came without any subtitle, makes one (setting on).
    pub(crate) fn ai_subtitle_if_missing(&self, item: &DownloadItem) -> bool {
        let s = self.settings().subtitles;
        if !s.ai || item.extra.music.is_some() || !matches!(item.kind, ItemKind::Video | ItemKind::Hls | ItemKind::Dash) {
            return false;
        }
        let path = item.path();
        if !is_media(&path) || is_audio(&path) || has_sidecar_subtitle(&path) {
            return false;
        }
        let core = self.clone();
        let item = item.clone();
        tokio::spawn(async move {
            match core.has_subtitle_stream(&path).await {
                Some((true, _)) => {}
                Some((false, duration)) if duration.is_none_or(|d| d <= AUTO_MAX) => {
                    let _ = core.run_ai(&item, Output::Subtitle, false).await;
                }
                _ => {}
            }
        });
        true
    }

    /// "Make a subtitle with AI" / "Transcribe to text" (menu).
    pub fn ai_transcribe_now(&self, id: &str, text: bool) -> Result<()> {
        let item = self.item(id).context("download não encontrado")?;
        if item.status != Status::Completed || !is_media(&item.path()) {
            bail!("só dá para usar a IA num vídeo ou áudio já baixado");
        }
        transcribe::cpu_ok()?;
        let core = self.clone();
        tokio::spawn(async move {
            let _ = core.run_ai(&item, if text { Output::Text } else { Output::Subtitle }, true).await;
        });
        Ok(())
    }

    async fn run_ai(&self, item: &DownloadItem, out: Output, manual: bool) -> Result<()> {
        let id = item.id.clone();
        let result = self.run_ai_inner(item, out).await;
        match &result {
            Ok(files) => {
                self.set_ai(&id, "done", None, files.clone(), None);
                if manual {
                    let names: Vec<String> = files.iter().filter_map(|f| f.file_name().map(|n| n.to_string_lossy().into_owned())).collect();
                    self.emit(CoreEvent::Notify {
                        title: if out == Output::Text { "Transcrição pronta".into() } else { "Legenda pronta".into() },
                        body: format!("{} ficou ao lado do arquivo.", names.join(", ")),
                    });
                }
            }
            Err(e) => {
                tracing::warn!(item = %id, "AI subtitle: {e:#}");
                self.set_ai(&id, "failed", None, Vec::new(), Some(format!("{e:#}")));
                if manual {
                    self.emit(CoreEvent::Notify { title: "A IA não conseguiu".into(), body: format!("{}: {e:#}", item.file_name) });
                }
            }
        }
        result.map(|_| ())
    }

    async fn run_ai_inner(&self, item: &DownloadItem, out: Output) -> Result<Vec<PathBuf>> {
        let id = item.id.clone();
        self.set_ai(&id, "waiting", None, Vec::new(), None);
        let _turn = ONE_AT_A_TIME.lock().await;
        let model = self.voice_model(&id).await?;
        let ffmpeg = self.ffmpeg().await;
        let path = item.path();
        self.set_ai(&id, "transcribing", Some(0), Vec::new(), None);
        let samples = transcribe::load_audio(&ffmpeg, &path).await?;
        let progress = Arc::new(AtomicU8::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        // The list follows along while the model works.
        let watcher = {
            let core = self.clone();
            let id = id.clone();
            let progress = progress.clone();
            tokio::spawn(async move {
                let mut last = 0;
                loop {
                    tokio::time::sleep(Duration::from_millis(1500)).await;
                    let p = progress.load(Ordering::Relaxed);
                    if p != last {
                        last = p;
                        core.set_ai(&id, "transcribing", Some(p), Vec::new(), None);
                    }
                }
            })
        };
        let t = tokio::task::spawn_blocking({
            let progress = progress.clone();
            move || transcribe::transcribe(&model, &samples, progress, stop)
        })
        .await;
        watcher.abort();
        let t = t.context("a IA parou")??;
        if t.pieces.is_empty() {
            bail!("não há fala neste arquivo");
        }
        let file = match out {
            Output::Subtitle => {
                let p = transcribe::subtitle_path(&path, &t.language);
                std::fs::write(&p, format!("\u{feff}{}", transcribe::to_srt(&t)))?;
                p
            }
            Output::Text => {
                let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                let p = path.with_file_name(format!("{stem} - transcrição.txt"));
                std::fs::write(&p, format!("\u{feff}{}", transcribe::to_text(&t)))?;
                p
            }
        };
        tracing::info!(file = %file.display(), language = %t.language, "AI transcript saved");
        Ok(vec![file])
    }

    fn set_ai(&self, id: &str, state: &str, progress: Option<u8>, files: Vec<PathBuf>, error: Option<String>) {
        self.with_item(id, |i| {
            i.extra.subtitle = Some(SubtitleState {
                state: state.into(),
                kind: "ai".into(),
                files,
                source: Some("IA".into()),
                error,
                progress,
            })
        });
    }

    async fn ffmpeg(&self) -> PathBuf {
        if self.0.ffmpeg_path.lock().is_none() {
            self.sync_ffmpeg_path().await;
        }
        self.0.ffmpeg_path.lock().clone().unwrap_or_else(|| PathBuf::from("ffmpeg"))
    }

    /// Whether the video already carries a subtitle, and how long it is (ffmpeg's report).
    async fn has_subtitle_stream(&self, path: &Path) -> Option<(bool, Option<Duration>)> {
        let ffmpeg = self.ffmpeg().await;
        let mut cmd = tokio::process::Command::new(ffmpeg);
        cmd.args(["-hide_banner", "-nostdin", "-i"]).arg(path).kill_on_drop(true);
        #[cfg(windows)]
        {
            cmd.creation_flags(0x0800_0000);
        }
        let out = cmd.output().await.ok()?;
        let info = String::from_utf8_lossy(&out.stderr);
        if !info.contains("Stream #") {
            return None;
        }
        let has_sub = info.lines().any(|l| l.contains("Stream #") && l.contains("Subtitle:"));
        let duration = info.lines().find_map(|l| {
            let d = l.trim().strip_prefix("Duration: ")?.split(',').next()?;
            let mut it = d.split(':');
            let (h, m, s) = (it.next()?.parse::<f64>().ok()?, it.next()?.parse::<f64>().ok()?, it.next()?.parse::<f64>().ok()?);
            Some(Duration::from_secs_f64(h * 3600.0 + m * 60.0 + s))
        });
        Some((has_sub, duration))
    }

    /// The voice model, downloaded the first time (its progress shows on the item).
    async fn voice_model(&self, id: &str) -> Result<PathBuf> {
        let file = transcribe::model_file(&self.settings().subtitles.ai_model);
        let dir = self.0.data_dir.join("tools").join("whisper");
        let path = dir.join(file);
        if path.is_file() {
            return Ok(path);
        }
        std::fs::create_dir_all(&dir)?;
        self.set_ai(id, "model", Some(0), Vec::new(), None);
        let client = reqwest::Client::builder()
            .user_agent(concat!("DestinoDownloader/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(Duration::from_secs(20))
            .build()?;
        let mut resp = client.get(transcribe::model_url(file)).send().await?.error_for_status().context("não deu para baixar o modelo de voz")?;
        let total = resp.content_length();
        let part = path.with_extension("part");
        let mut f = tokio::fs::File::create(&part).await?;
        let mut done: u64 = 0;
        let mut last = 0u8;
        use tokio::io::AsyncWriteExt;
        while let Some(chunk) = resp.chunk().await.context("o download do modelo de voz parou")? {
            f.write_all(&chunk).await?;
            done += chunk.len() as u64;
            if let Some(t) = total {
                let p = (done * 100 / t.max(1)) as u8;
                if p != last {
                    last = p;
                    self.set_ai(id, "model", Some(p), Vec::new(), None);
                }
            }
        }
        f.flush().await?;
        drop(f);
        if total.is_some_and(|t| t != done) || done < 10_000_000 {
            let _ = std::fs::remove_file(&part);
            bail!("o modelo de voz veio incompleto; tente de novo");
        }
        std::fs::rename(&part, &path)?;
        tracing::info!(file = %path.display(), "voice model downloaded");
        Ok(path)
    }
}

fn ext(p: &Path) -> String {
    p.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default()
}

fn is_media(p: &Path) -> bool {
    MEDIA.contains(&ext(p).as_str())
}

fn is_audio(p: &Path) -> bool {
    matches!(ext(p).as_str(), "mp3" | "m4a" | "aac" | "ogg" | "opus" | "wav" | "flac" | "wma")
}

/// A `.srt`/`.vtt`/`.ass` next to the video with its name.
fn has_sidecar_subtitle(video: &Path) -> bool {
    let (Some(dir), Some(stem)) = (video.parent(), video.file_stem().map(|s| s.to_string_lossy().to_lowercase())) else { return false };
    std::fs::read_dir(dir).into_iter().flatten().flatten().any(|e| {
        let n = e.file_name().to_string_lossy().to_lowercase();
        n.starts_with(&stem) && (n.ends_with(".srt") || n.ends_with(".vtt") || n.ends_with(".ass"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_media_without_a_subtitle_qualifies() {
        let tmp = tempfile::tempdir().unwrap();
        let v = tmp.path().join("Aula 1.mp4");
        std::fs::write(&v, b"x").unwrap();
        assert!(is_media(&v) && !is_audio(&v));
        assert!(!has_sidecar_subtitle(&v));
        std::fs::write(tmp.path().join("Aula 1.pt-BR.srt"), b"1").unwrap();
        assert!(has_sidecar_subtitle(&v));
        assert!(is_audio(Path::new("a.MP3")) && !is_media(Path::new("a.zip")));
    }
}
