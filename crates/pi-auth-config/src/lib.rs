#![forbid(unsafe_code)]
#![allow(clippy::module_name_repetitions)]

mod env;
mod error;

use std::fmt;

pub use env::{EnvProvider, OpenAiAuth, ProcessEnv};
pub use error::AuthConfigError;

/// Secret string value that redacts itself in formatted output.
#[derive(Clone, PartialEq, Eq)]
pub struct SecretString(String);

impl SecretString {
    /// Creates a new secret string.
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    /// Exposes the secret for request construction.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for SecretString {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("<redacted>")
    }
}

impl fmt::Display for SecretString {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("<redacted>")
    }
}

/// `OpenAI` API-key credential loaded from an auth file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenAiAuthFileEntry {
    pub api_key: SecretString,
    pub base_url: Option<url::Url>,
}
