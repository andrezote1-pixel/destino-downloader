//! Engine error type and its classification.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Every error the engine reports. Cloneable and serializable so it can be stored and forwarded
/// to the UI; [`EngineError::user_message`] gives a human-readable sentence.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum EngineError {
    /// The server answered with an unexpected HTTP status.
    #[error("server responded with HTTP {status}")]
    Http {
        /// HTTP status code.
        status: u16,
    },
    /// Connection-level failure (DNS, refused, reset, TLS, protocol error).
    #[error("network error: {message}")]
    Network {
        /// Details.
        message: String,
    },
    /// No data arrived within the configured read/connect timeout.
    #[error("connection timed out")]
    Timeout,
    /// Local file-system failure.
    #[error("disk error: {message}")]
    Io {
        /// Details.
        message: String,
    },
    /// Not enough free space on the destination volume.
    #[error("not enough disk space: {needed} bytes needed, {available} available")]
    NoSpace {
        /// Bytes required.
        needed: u64,
        /// Bytes available.
        available: u64,
    },
    /// The remote resource changed since the download started (ETag/Last-Modified/size/content).
    #[error("the file on the server has changed since the download started")]
    ValidatorMismatch,
    /// An operation needed byte ranges, but the server does not support them.
    #[error("the server does not support resuming (byte ranges)")]
    RangeNotSupported,
    /// The server requires (different) credentials.
    #[error("authentication required")]
    AuthRequired,
    /// The (signed/temporary) download link is no longer valid; refresh the address.
    #[error("the download link has expired")]
    LinkExpired,
    /// The site answered with a bot check (Cloudflare's "Just a moment...") that only a web
    /// browser can pass.
    #[error("the site only lets a web browser download this file")]
    BrowserCheck,
    /// A web page came back where a file was expected (an error or check page).
    #[error("the server sent a web page instead of the file")]
    WebPage,
    /// Checksum verification failed after completion. The file is kept at `path`.
    #[error("checksum mismatch: expected {expected}, got {actual}")]
    ChecksumMismatch {
        /// Expected hex digest.
        expected: String,
        /// Computed hex digest.
        actual: String,
        /// Path of the downloaded file.
        path: PathBuf,
    },
    /// The download was cancelled.
    #[error("download cancelled")]
    Cancelled,
    /// The download was paused; resume it with the state from `pause()`/`checkpoint()`.
    #[error("download paused")]
    Paused,
    /// The URL is malformed or uses an unsupported scheme.
    #[error("invalid URL: {message}")]
    InvalidUrl {
        /// Details.
        message: String,
    },
    /// The destination file exists and the conflict policy is `Fail`.
    #[error("file already exists: {}", path.display())]
    FileExists {
        /// The existing path.
        path: PathBuf,
    },
    /// Permanent FTP failure (e.g. `550` file not found). Temporary FTP failures are reported
    /// as [`EngineError::Network`].
    #[error("FTP error: {message}")]
    Ftp {
        /// Details.
        message: String,
    },
    /// HLS playlist/segment failure.
    #[error("HLS error: {message}")]
    Hls {
        /// Details.
        message: String,
    },
    /// DASH manifest/segment failure.
    #[error("DASH error: {message}")]
    Dash {
        /// Details.
        message: String,
    },
    /// ffmpeg remux/mux failure.
    #[error("ffmpeg failed: {message}")]
    Remux {
        /// Details.
        message: String,
    },
    /// The resource uses a feature the engine does not implement (e.g. DRM, live streams).
    #[error("unsupported: {message}")]
    Unsupported {
        /// Details.
        message: String,
    },
    /// The resume state is inconsistent or does not match the files on disk.
    #[error("invalid resume state: {message}")]
    InvalidResumeState {
        /// Details.
        message: String,
    },
    /// Internal invariant violation (a bug).
    #[error("internal error: {message}")]
    Internal {
        /// Details.
        message: String,
    },
}

impl EngineError {
    /// `true` if retrying the same operation later may succeed (network hiccups, timeouts,
    /// `5xx`, `408`, `429`). Fatal errors (`404`, auth, disk full, validator mismatch, …) are
    /// not transient.
    pub fn is_transient(&self) -> bool {
        match self {
            EngineError::Http { status } => {
                matches!(*status, 408 | 425 | 429 | 500..=599)
            }
            EngineError::Network { .. } | EngineError::Timeout => true,
            _ => false,
        }
    }

    /// A short sentence suitable for showing to end users (Destino Downloader: em português do
    /// Brasil, a língua única do programa).
    pub fn user_message(&self) -> String {
        match self {
            EngineError::Http { status: 401 } | EngineError::AuthRequired => {
                "O servidor pede usuário e senha (ou recusou os que foram informados).".into()
            }
            EngineError::Http { status: 403 } => "O servidor negou o acesso ao arquivo (HTTP 403). O link pode ter expirado.".into(),
            EngineError::Http { status: 404 } => "O arquivo não foi encontrado no servidor (HTTP 404).".into(),
            EngineError::Http { status: 410 } => "O arquivo não está mais disponível no servidor (HTTP 410). O link pode ter expirado.".into(),
            EngineError::Http { status } if (500..=599).contains(status) => {
                format!("O servidor teve um erro interno (HTTP {status}). Tente de novo mais tarde.")
            }
            EngineError::Http { status } => format!("O servidor respondeu com HTTP {status}."),
            EngineError::Network { message } => format!("Problema de rede: {message}."),
            EngineError::Timeout => "A conexão demorou demais para responder. Confira a internet e tente de novo.".into(),
            EngineError::Io { message } => format!("Não foi possível gravar o arquivo: {message}."),
            EngineError::NoSpace { needed, available } => format!(
                "Espaço insuficiente no disco (faltam {} MiB, há {} MiB livres).",
                needed.div_ceil(1 << 20),
                available / (1 << 20)
            ),
            EngineError::ValidatorMismatch => {
                "O arquivo no servidor mudou desde o início do download. Recomece o download.".into()
            }
            EngineError::RangeNotSupported => "O servidor não permite retomar este download.".into(),
            EngineError::LinkExpired => {
                "O link de download expirou. Pegue o endereço novo na página do arquivo.".into()
            }
            EngineError::BrowserCheck => {
                "Este site só deixa baixar o arquivo pelo navegador (ele verifica se é um robô). Baixe pelo navegador.".into()
            }
            EngineError::WebPage => {
                "O servidor enviou uma página da web em vez do arquivo. O link pode ter expirado ou só funcionar no navegador.".into()
            }
            EngineError::ChecksumMismatch { .. } => {
                "O arquivo baixado não confere com a soma de verificação; ele pode estar corrompido.".into()
            }
            EngineError::Cancelled => "O download foi cancelado.".into(),
            EngineError::Paused => "O download está pausado.".into(),
            EngineError::InvalidUrl { message } => format!("O endereço não é válido: {message}."),
            EngineError::FileExists { path } => format!("O arquivo {} já existe.", path.display()),
            EngineError::Ftp { message } => format!("Erro de FTP: {message}."),
            EngineError::Hls { message } => format!("Não foi possível baixar a transmissão HLS: {message}."),
            EngineError::Dash { message } => format!("Não foi possível baixar a transmissão DASH: {message}."),
            EngineError::Remux { message } => format!("Não foi possível juntar o vídeo: {message}."),
            EngineError::Unsupported { message } => format!("Este download não é suportado: {message}."),
            EngineError::InvalidResumeState { message } => {
                format!("O estado salvo do download não pode ser usado ({message}); recomece o download.")
            }
            EngineError::Internal { message } => format!("Erro interno: {message}."),
        }
    }

    pub(crate) fn network(e: impl std::fmt::Display) -> Self {
        EngineError::Network {
            message: e.to_string(),
        }
    }

    pub(crate) fn internal(e: impl std::fmt::Display) -> Self {
        EngineError::Internal {
            message: e.to_string(),
        }
    }

    /// Maps an I/O error from the destination file system (detects "disk full").
    pub(crate) fn from_io(e: &std::io::Error, needed: u64) -> Self {
        if is_no_space(e) {
            EngineError::NoSpace {
                needed,
                available: 0,
            }
        } else {
            EngineError::Io {
                message: e.to_string(),
            }
        }
    }
}

/// `true` for "disk full"/"quota exceeded" errors on all supported platforms.
pub(crate) fn is_no_space(e: &std::io::Error) -> bool {
    if e.kind() == std::io::ErrorKind::StorageFull || e.kind() == std::io::ErrorKind::QuotaExceeded
    {
        return true;
    }
    match e.raw_os_error() {
        // ERROR_HANDLE_DISK_FULL (39), ERROR_DISK_FULL (112)
        #[cfg(windows)]
        Some(39) | Some(112) => true,
        // ENOSPC, EDQUOT
        #[cfg(unix)]
        Some(28) | Some(122) => true,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transient_classification() {
        assert!(EngineError::Http { status: 503 }.is_transient());
        assert!(EngineError::Http { status: 429 }.is_transient());
        assert!(EngineError::Http { status: 408 }.is_transient());
        assert!(!EngineError::Http { status: 404 }.is_transient());
        assert!(!EngineError::Http { status: 410 }.is_transient());
        assert!(EngineError::Timeout.is_transient());
        assert!(EngineError::network("reset").is_transient());
        assert!(!EngineError::ValidatorMismatch.is_transient());
        assert!(
            !EngineError::NoSpace {
                needed: 1,
                available: 0
            }
            .is_transient()
        );
        assert!(!EngineError::AuthRequired.is_transient());
        assert!(!EngineError::Cancelled.is_transient());
        assert!(
            !EngineError::Ftp {
                message: "550 not found".into()
            }
            .is_transient()
        );
    }

    #[test]
    fn messages_and_serde() {
        let e = EngineError::Http { status: 404 };
        assert!(e.user_message().contains("não foi encontrado"));
        let json = serde_json::to_string(&e).unwrap();
        assert_eq!(json, r#"{"kind":"http","status":404}"#);
        let back: EngineError = serde_json::from_str(&json).unwrap();
        assert_eq!(back, e);
    }

    #[test]
    fn no_space_detection() {
        let e = std::io::Error::from(std::io::ErrorKind::StorageFull);
        assert!(is_no_space(&e));
        assert!(matches!(
            EngineError::from_io(&e, 5),
            EngineError::NoSpace { needed: 5, .. }
        ));
        let e = std::io::Error::from(std::io::ErrorKind::PermissionDenied);
        assert!(!is_no_space(&e));
    }
}
