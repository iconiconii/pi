use std::fmt;
use std::io;
use std::path::PathBuf;

use thiserror::Error;
use url::ParseError;

/// Errors produced while loading application configuration.
#[derive(Error)]
pub enum AppConfigError {
    #[error("HOME is required when PI_CODING_AGENT_DIR is not set")]
    MissingHome,

    #[error("failed to read settings file")]
    ReadSettings {
        path: PathBuf,
        #[source]
        source: io::Error,
    },

    #[error("failed to parse settings file")]
    ParseSettings {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },

    #[error("failed to read auth file")]
    ReadAuthFile {
        path: PathBuf,
        #[source]
        source: io::Error,
    },

    #[error("failed to parse auth file")]
    ParseAuthFile { path: PathBuf },

    #[error("invalid OpenAI baseUrl in auth file")]
    InvalidAuthBaseUrl {
        path: PathBuf,
        #[source]
        source: ParseError,
    },
}

impl fmt::Debug for AppConfigError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingHome => formatter.write_str("MissingHome"),
            Self::ReadSettings { path, source } => formatter
                .debug_struct("ReadSettings")
                .field("path", path)
                .field("source", source)
                .finish(),
            Self::ParseSettings { path, .. } => formatter
                .debug_struct("ParseSettings")
                .field("path", path)
                .field("source", &"<redacted>")
                .finish(),
            Self::ReadAuthFile { path, source } => formatter
                .debug_struct("ReadAuthFile")
                .field("path", path)
                .field("source", source)
                .finish(),
            Self::ParseAuthFile { path } => formatter
                .debug_struct("ParseAuthFile")
                .field("path", path)
                .finish(),
            Self::InvalidAuthBaseUrl { path, source } => formatter
                .debug_struct("InvalidAuthBaseUrl")
                .field("path", path)
                .field("source", source)
                .finish(),
        }
    }
}
