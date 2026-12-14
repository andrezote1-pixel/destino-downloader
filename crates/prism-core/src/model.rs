//! Domain types shared by storage, the manager and the UI (serialized camelCase).

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Milliseconds since the Unix epoch.
pub type Timestamp = i64;

pub fn now_ms() -> Timestamp {
    chrono::Utc::now().timestamp_millis()
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, Default)]
#[serde(rename_all = "lowercase")]
pub enum ItemKind {
    #[default]
    Http,
    Ftp,
    Hls,
    Dash,
    Video,
    Torrent,
}

impl ItemKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ItemKind::Http => "http",
            ItemKind::Ftp => "ftp",
            ItemKind::Hls => "hls",
            ItemKind::Dash => "dash",
            ItemKind::Video => "video",
            ItemKind::Torrent => "torrent",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s {
            "ftp" => ItemKind::Ftp,
            "hls" => ItemKind::Hls,
            "dash" => ItemKind::Dash,
            "video" => ItemKind::Video,
            "torrent" => ItemKind::Torrent,
            _ => ItemKind::Http,
        }
    }

    /// Guess the job kind from a URL.
    pub fn from_url(url: &str) -> Self {
        let lower = url.to_ascii_lowercase();
        let path = lower.split(['?', '#']).next().unwrap_or("");
        if lower.starts_with("magnet:") || path.ends_with(".torrent") {
            ItemKind::Torrent
        } else if lower.starts_with("ftp://") || lower.starts_with("ftps://") {
            ItemKind::Ftp
        } else if path.ends_with(".m3u8") {
            ItemKind::Hls
        } else if path.ends_with(".mpd") {
            ItemKind::Dash
        } else {
            ItemKind::Http
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, Default)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    /// Added but not started ("Download later").
    #[default]
    Idle,
    /// Waiting for a free slot in its queue.
    Queued,
    Connecting,
    Downloading,
    Retrying,
    Paused,
    /// Post-processing: muxing, verifying checksum, antivirus scan.
    Processing,
    Completed,
    Failed,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Status::Idle => "idle",
            Status::Queued => "queued",
            Status::Connecting => "connecting",
            Status::Downloading => "downloading",
            Status::Retrying => "retrying",
            Status::Paused => "paused",
            Status::Processing => "processing",
            Status::Completed => "completed",
            Status::Failed => "failed",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s {
            "queued" => Status::Queued,
            "connecting" => Status::Connecting,
            "downloading" => Status::Downloading,
            "retrying" => Status::Retrying,
            "paused" => Status::Paused,
            "processing" => Status::Processing,
            "completed" => Status::Completed,
            "failed" => Status::Failed,
            _ => Status::Idle,
        }
    }

    /// A job is running (holds a queue slot).
    pub fn is_active(self) -> bool {
        matches!(
            self,
            Status::Connecting | Status::Downloading | Status::Retrying | Status::Processing
        )
    }

    pub fn is_finished(self) -> bool {
        self == Status::Completed
    }
}

/// One entry of the download list.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct DownloadItem {
    pub id: String,
    pub kind: ItemKind,
    pub url: String,
    pub final_url: Option<String>,
    pub file_name: String,
    pub save_dir: PathBuf,
    pub size: Option<u64>,
    pub downloaded: u64,
    pub status: Status,
    pub error: Option<String>,
    pub category: String,
    pub queue_id: Option<String>,
    pub description: String,
    pub referer: Option<String>,
    pub added_at: Timestamp,
    pub last_try_at: Option<Timestamp>,
    pub finished_at: Option<Timestamp>,
    pub resumable: Option<bool>,
    pub connections: u8,
    /// Per-download limit in bytes/s (0 = none).
    pub speed_limit: u64,
    /// Expected checksum as `algo:hex`.
    pub checksum: Option<String>,
    pub trashed: bool,
    /// Order inside its queue.
    pub position: i64,
    pub mirrors: Vec<String>,
    pub grabber_project: Option<String>,
    /// Serialized `prism_engine::DownloadRequest` (or video/torrent job spec).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub request: Option<serde_json::Value>,
    /// Serialized engine resume state (never sent to the UI).
    #[serde(skip)]
    pub resume: Option<serde_json::Value>,
    /// Video job details (title, thumbnail, chosen format) for UI display.
    pub media: Option<MediaInfo>,
    /// Kept in the list: "Remove completed" leaves it (#217).
    #[serde(default)]
    pub pinned: bool,
    /// Destino: what else this download carries (finish action, order, extraction, package).
    #[serde(default)]
    pub extra: ItemExtra,
}

/// Destino: per-download options and states that Prism didn't have.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct ItemExtra {
    /// Run once this download finishes (shut down, sleep…), then forgotten.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on_complete: Option<PostAction>,
    /// Download in order, to watch while downloading.
    pub sequential: bool,
    /// The package (a group of links added together) it belongs to.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub package: Option<String>,
    /// Unpacking after it finished.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub extract: Option<ExtractState>,
    /// Torrent sharing after it finished.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seeding: Option<SeedState>,
    /// A song (music video or audio): what to look its lyrics up by.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub music: Option<MusicTag>,
    /// The subtitle (or lyrics) Destino looked for after it finished.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subtitle: Option<SubtitleState>,
    /// The audio track the page loaded apart from this video (Instagram, Facebook): downloaded
    /// and joined into the file once the video is in.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audio_track: Option<AudioTrack>,
    /// Joining that audio: `running`, `done`, `failed`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub merge: Option<String>,
    /// A song's cover and details from a music catalogue.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tags: Option<TagState>,
    /// The format picked in the download window: converted once downloaded, keeping only the
    /// converted file.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub convert: Option<ConvertState>,
    /// Mega: the file's key (hex); the download is decrypted once finished, then this clears.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mega: Option<String>,
}

/// Destino: converting a download (PDF → Word, a book for the iPad…).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct ConvertState {
    /// The extension it becomes: `docx`, `pdf`, `epub`, `xlsx`, `csv`…
    pub to: String,
    /// Hand it to the iPad afterwards (QR code → the Books app).
    pub ipad: bool,
    /// `waiting` (to be downloaded), `running`, `done`, `failed`.
    pub state: String,
    pub error: Option<String>,
    /// The name it was downloaded under.
    pub original: Option<String>,
}

/// Destino: what the download window asks to convert into.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct ConvertChoice {
    pub to: String,
    pub ipad: bool,
}

impl ConvertChoice {
    pub fn into_state(self) -> Option<ConvertState> {
        (!self.to.trim().is_empty()).then(|| ConvertState {
            to: self.to.trim().trim_start_matches('.').to_ascii_lowercase(),
            ipad: self.ipad,
            state: "waiting".into(),
            ..Default::default()
        })
    }
}

/// Destino: an audio track to join into a downloaded video.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct AudioTrack {
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub referer: Option<String>,
    pub cookies: Option<String>,
    pub user_agent: Option<String>,
}

/// Destino: a song's artist and title, and its length (to pick lyrics timed to this version).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct MusicTag {
    pub artist: Option<String>,
    pub track: Option<String>,
    /// The video's title, when the site gave no artist and track.
    pub title: String,
    pub duration: Option<f64>,
    /// The channel ("AnittaVEVO", "Jorge e Mateus - Topic"): a hint for the artist.
    pub channel: Option<String>,
    /// The lyrics were asked for ("Include the lyrics" in the video window).
    pub lyrics: bool,
    /// Downloaded as audio only (MP3/M4A…), not as a video.
    pub audio: bool,
}

/// Destino: the cover and details a song got from a music catalogue.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct TagState {
    /// `searching`, `done`, `none` (not found: the file stays as it came), `failed`.
    pub state: String,
    /// `iTunes` or `Deezer`.
    pub source: Option<String>,
    pub artist: Option<String>,
    pub title: Option<String>,
    pub album: Option<String>,
    pub year: Option<String>,
    pub error: Option<String>,
}

/// Destino: the Brazilian Portuguese subtitle (or the lyrics) of a finished download.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct SubtitleState {
    /// `searching`, `done`, `none` (nothing found), `nokey` (only OpenSubtitles had it),
    /// `failed`.
    pub state: String,
    /// `lyrics` or `subtitle`.
    pub kind: String,
    /// Files saved (one per video in a torrent).
    pub files: Vec<PathBuf>,
    /// Where it came from (`LRCLIB`, `OpenSubtitles`, `Podnapisi`, `IA`).
    pub source: Option<String>,
    pub error: Option<String>,
    /// Destino's AI subtitles: how far it is (0–100) while `model` (downloading the voice
    /// model, the first time) or `transcribing`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub progress: Option<u8>,
}

/// Destino: where unpacking a finished archive stands.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct ExtractState {
    /// "waiting" (other volumes still downloading), "running", "done", "password", "failed".
    pub state: String,
    /// 0–1 while running.
    pub progress: f32,
    pub dir: Option<PathBuf>,
    pub files: usize,
    pub error: Option<String>,
}

/// Destino: a finished torrent still sharing.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct SeedState {
    pub active: bool,
    pub uploaded: u64,
    pub upload_speed: u64,
    pub ratio: f64,
    pub peers: u32,
    /// Why it stopped: "ratio", "time", "user".
    pub stopped: Option<String>,
}

impl DownloadItem {
    pub fn path(&self) -> PathBuf {
        self.save_dir.join(&self.file_name)
    }
}

/// Extra info for video/stream items shown in the UI.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct MediaInfo {
    pub title: Option<String>,
    pub thumbnail: Option<String>,
    pub duration: Option<f64>,
    pub quality: Option<String>,
    pub site: Option<String>,
    pub page_url: Option<String>,
    /// 1-based position in the playlist it was picked from.
    pub playlist_index: Option<u32>,
    /// Only this part of the video is downloaded.
    pub section: Option<prism_video::Section>,
}

/// Live, non-persisted progress of a running item (sent ~4×/s to the UI).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub id: String,
    pub status: Status,
    pub downloaded: u64,
    pub size: Option<u64>,
    pub speed: u64,
    pub eta_secs: Option<u64>,
    pub connections: u32,
    /// Human-readable detail: "Muxing", "Retrying in 4 s", ...
    pub detail: Option<String>,
    /// Share done (0–1) when the size isn't known until the end (a part of a video, cut by
    /// ffmpeg): the bar follows it instead of `downloaded / size`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fraction: Option<f64>,
}

/// Segment layout for the details window visualization.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct SegmentInfo {
    pub start: u64,
    pub pos: u64,
    pub end: u64,
    pub speed: u64,
    pub state: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct Category {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub extensions: Vec<String>,
    /// Absolute folder; `None` → `<default dir>/<name>` (or default dir when category folders are off).
    pub save_dir: Option<PathBuf>,
    pub builtin: bool,
    pub position: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct Queue {
    pub id: String,
    pub name: String,
    pub max_concurrent: u32,
    /// Bytes/s (0 = unlimited).
    pub speed_limit: u64,
    pub position: i64,
    pub builtin: bool,
    pub schedule: Schedule,
    /// Whether the queue is currently processing (started by user or schedule).
    pub running: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Schedule {
    pub enabled: bool,
    /// "HH:MM" local time.
    pub start_time: Option<String>,
    pub stop_time: Option<String>,
    /// ISO weekdays 1 = Monday … 7 = Sunday. Empty = every day.
    pub days: Vec<u8>,
    /// Run once on `date` ("YYYY-MM-DD") instead of repeating.
    pub once_date: Option<String>,
    /// Re-check failed items when the queue starts.
    pub retry_failed: bool,
    pub on_complete: PostAction,
    /// Wake the computer from sleep to start (where supported).
    pub wake: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(tag = "type", content = "value", rename_all = "lowercase")]
pub enum PostAction {
    #[default]
    None,
    Exit,
    Sleep,
    Hibernate,
    Shutdown,
    Lock,
    Sound,
    Command(String),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct GrabberProject {
    pub id: String,
    pub name: String,
    pub config: serde_json::Value,
    pub results: serde_json::Value,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
