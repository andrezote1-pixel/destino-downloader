//! Destino: speech to text inside the program (whisper.cpp, built into Destino — no other
//! program to install). Makes a subtitle (.srt) for a video that has none, or the text of a
//! recording (.txt). The voice model is downloaded once (Hugging Face, whisper.cpp's models).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

use anyhow::{Context, Result, bail};

/// The models offered: (setting value, file, approximate size in MB).
pub const MODELS: &[(&str, &str, u64)] = &[
    ("base", "ggml-base.bin", 148),
    ("small", "ggml-small.bin", 488),
    ("turbo", "ggml-large-v3-turbo-q5_0.bin", 574),
];

pub fn model_file(setting: &str) -> &'static str {
    MODELS.iter().find(|m| m.0 == setting).map(|m| m.1).unwrap_or("ggml-small.bin")
}

pub fn model_url(file: &str) -> String {
    format!("https://huggingface.co/ggerganov/whisper.cpp/resolve/main/{file}")
}

/// One piece of speech: start and end in milliseconds, and what was said.
#[derive(Debug, Clone, PartialEq)]
pub struct Piece {
    pub start_ms: i64,
    pub end_ms: i64,
    pub text: String,
}

/// What came out: the pieces and the language heard (`pt`, `en`…).
#[derive(Debug, Clone, Default)]
pub struct Transcript {
    pub language: String,
    pub pieces: Vec<Piece>,
}

/// Reads the sound of any audio or video file as 16 kHz mono samples (ffmpeg).
pub async fn load_audio(ffmpeg: &Path, file: &Path) -> Result<Vec<f32>> {
    let mut cmd = tokio::process::Command::new(ffmpeg);
    cmd.args(["-hide_banner", "-loglevel", "error", "-nostdin", "-i"])
        .arg(file)
        .args(["-vn", "-ac", "1", "-ar", "16000", "-f", "f32le", "-"])
        .kill_on_drop(true);
    #[cfg(windows)]
    {
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd.output().await.context("ffmpeg")?;
    if !out.status.success() {
        bail!("não deu para ler o som do arquivo: {}", String::from_utf8_lossy(&out.stderr).trim());
    }
    let samples: Vec<f32> = out
        .stdout
        .chunks_exact(4)
        .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .collect();
    if samples.len() < 16_000 / 2 {
        bail!("o arquivo não tem som");
    }
    Ok(samples)
}

/// Runs the model over the samples (blocking: call it from a blocking thread). `progress`
/// follows 0–100; `stop` cancels.
pub fn transcribe(model: &Path, samples: &[f32], progress: Arc<AtomicU8>, stop: Arc<AtomicBool>) -> Result<Transcript> {
    use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};
    cpu_ok()?;
    silence_logs();
    let ctx = WhisperContext::new_with_params(model.to_string_lossy().as_ref(), WhisperContextParameters::default())
        .map_err(|e| anyhow::anyhow!("o modelo de voz não abriu ({e}); apague-o para baixar de novo"))?;
    let mut state = ctx.create_state().map_err(|e| anyhow::anyhow!("{e}"))?;
    let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
    params.set_n_threads(threads.saturating_sub(1).clamp(1, 8) as i32);
    params.set_language(Some("auto"));
    params.set_translate(false);
    params.set_print_special(false);
    params.set_print_progress(false);
    params.set_print_realtime(false);
    params.set_print_timestamps(false);
    params.set_suppress_blank(true);
    let p = progress.clone();
    params.set_progress_callback_safe(move |pct: i32| p.store(pct.clamp(0, 100) as u8, Ordering::Relaxed));
    let s = stop.clone();
    params.set_abort_callback_safe(move || s.load(Ordering::Relaxed));
    state.full(params, samples).map_err(|e| {
        if stop.load(Ordering::Relaxed) {
            anyhow::anyhow!("cancelado")
        } else {
            anyhow::anyhow!("a IA não conseguiu transcrever ({e})")
        }
    })?;
    let language = whisper_rs::get_lang_str(state.full_lang_id_from_state()).unwrap_or("").to_string();
    let mut pieces = Vec::new();
    for seg in state.as_iter() {
        let text = seg.to_str_lossy().map(|t| t.trim().to_string()).unwrap_or_default();
        if text.is_empty() || is_noise(&text) {
            continue;
        }
        pieces.push(Piece { start_ms: seg.start_timestamp() * 10, end_ms: seg.end_timestamp() * 10, text });
    }
    progress.store(100, Ordering::Relaxed);
    Ok(Transcript { language, pieces })
}

/// The built-in model uses AVX2 (every Intel/AMD processor since about 2013): checked first,
/// so an older one gets a message instead of a crash.
pub fn cpu_ok() -> Result<()> {
    #[cfg(target_arch = "x86_64")]
    {
        if !(std::arch::is_x86_feature_detected!("avx2") && std::arch::is_x86_feature_detected!("fma") && std::arch::is_x86_feature_detected!("f16c")) {
            bail!("o processador deste computador é antigo demais para a IA de legendas (precisa de AVX2)");
        }
    }
    Ok(())
}

fn silence_logs() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(whisper_rs::install_logging_hooks);
}

/// Whisper's usual marks for music or silence, not speech.
fn is_noise(t: &str) -> bool {
    let t = t.trim_matches(|c: char| c == '[' || c == ']' || c == '(' || c == ')' || c == '♪' || c.is_whitespace()).to_lowercase();
    t.is_empty() || matches!(t.as_str(), "música" | "music" | "musica" | "silêncio" | "silence" | "blank_audio" | "aplausos" | "applause")
}

fn stamp(ms: i64) -> String {
    let ms = ms.max(0);
    format!("{:02}:{:02}:{:02},{:03}", ms / 3_600_000, ms / 60_000 % 60, ms / 1000 % 60, ms % 1000)
}

/// The subtitle file's text (SubRip).
pub fn to_srt(t: &Transcript) -> String {
    let mut out = String::new();
    for (i, p) in t.pieces.iter().enumerate() {
        let end = p.end_ms.max(p.start_ms + 500);
        out.push_str(&format!("{}\n{} --> {}\n{}\n\n", i + 1, stamp(p.start_ms), stamp(end), p.text));
    }
    out
}

/// The plain text: one paragraph per pause of 2 seconds or more.
pub fn to_text(t: &Transcript) -> String {
    let mut out = String::new();
    let mut last_end = None::<i64>;
    for p in &t.pieces {
        if let Some(e) = last_end {
            out.push_str(if p.start_ms - e >= 2000 { "\n\n" } else { " " });
        }
        out.push_str(&p.text);
        last_end = Some(p.end_ms);
    }
    out.push('\n');
    out
}

/// `Aula.mp4` → `Aula.pt-BR.srt` (Portuguese) or `Aula.en.srt`.
pub fn subtitle_path(video: &Path, language: &str) -> PathBuf {
    let tag = match language {
        "pt" | "" => "pt-BR".to_string(),
        l => l.to_string(),
    };
    let stem = video.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    video.with_file_name(format!("{stem}.{tag}.srt"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Transcript {
        Transcript {
            language: "pt".into(),
            pieces: vec![
                Piece { start_ms: 0, end_ms: 2500, text: "Bom dia, turma.".into() },
                Piece { start_ms: 2600, end_ms: 5000, text: "Hoje vamos falar de juros.".into() },
                Piece { start_ms: 9000, end_ms: 3_725_120, text: "Fim.".into() },
            ],
        }
    }

    #[test]
    fn the_subtitle_and_the_text_come_out_right() {
        let srt = to_srt(&sample());
        assert!(srt.starts_with("1\n00:00:00,000 --> 00:00:02,500\nBom dia, turma.\n\n2\n00:00:02,600 --> 00:00:05,000\n"));
        assert!(srt.contains("3\n00:00:09,000 --> 01:02:05,120\nFim.\n"));
        assert_eq!(to_text(&sample()), "Bom dia, turma. Hoje vamos falar de juros.\n\nFim.\n");
        assert_eq!(subtitle_path(Path::new("C:/d/Aula 1.mp4"), "pt"), Path::new("C:/d/Aula 1.pt-BR.srt"));
        assert_eq!(subtitle_path(Path::new("C:/d/Talk.mkv"), "en"), Path::new("C:/d/Talk.en.srt"));
        assert!(is_noise("[Música]") && is_noise("(music)") && is_noise(" ♪ ") && !is_noise("Música boa"));
    }

    /// The whole path with whisper.cpp built in: a sample recording and a model given by
    /// `DESTINO_WHISPER_MODEL` / `DESTINO_WHISPER_WAV` (CI downloads them; skipped otherwise).
    #[tokio::test]
    async fn a_recording_becomes_text() {
        let (Ok(model), Ok(wav)) = (std::env::var("DESTINO_WHISPER_MODEL"), std::env::var("DESTINO_WHISPER_WAV")) else {
            eprintln!("modelo de voz ausente: teste pulado");
            return;
        };
        let ffmpeg = prism_video::tools::which(&format!("ffmpeg{}", std::env::consts::EXE_SUFFIX)).unwrap_or_else(|| PathBuf::from("ffmpeg"));
        let samples = load_audio(&ffmpeg, Path::new(&wav)).await.unwrap();
        let progress = Arc::new(AtomicU8::new(0));
        let t = tokio::task::spawn_blocking({
            let progress = progress.clone();
            move || transcribe(Path::new(&model), &samples, progress, Arc::new(AtomicBool::new(false)))
        })
        .await
        .unwrap()
        .unwrap();
        let text = to_text(&t).to_lowercase();
        eprintln!("[{}] {text}", t.language);
        if std::env::var("DESTINO_WHISPER_EXPECT").is_ok() {
            assert_eq!(t.language, "en");
            assert!(text.contains("country"), "{text}");
            assert_eq!(progress.load(Ordering::Relaxed), 100);
        }
    }
}
