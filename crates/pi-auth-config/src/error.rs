use thiserror::Error;
use url::ParseError;

/// Errors produced while loading authentication configuration.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum AuthConfigError {
    #[error("missing required environment variable {name}")]
    MissingEnv { name: &'static str },

    #[error("invalid URL in environment variable {name}")]
    InvalidBaseUrl {
        name: &'static str,
        #[source]
        source: ParseError,
    },
}
