use std::fs;
use std::io;
use std::path::Path;

use pi_auth_config::{OpenAiAuthFileEntry, SecretString};
use serde::Deserialize;
use serde_json::{Map, Value};
use url::Url;

use crate::AppConfigError;
use crate::safe_write::write_json_file;

/// Supported credentials loaded from the auth file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthFileCredential {
    ApiKey(OpenAiAuthFileEntry),
}

/// Loaded auth file credentials.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AuthFile {
    openai: Option<AuthFileCredential>,
}

impl AuthFile {
    /// Loads credentials from an auth JSON file.
    ///
    /// # Errors
    ///
    /// Returns an error when the auth file exists but cannot be read, parsed,
    /// or contains an invalid supported credential value.
    pub fn load(path: impl AsRef<Path>) -> Result<Self, AppConfigError> {
        let path = path.as_ref();
        let content = match fs::read_to_string(path) {
            Ok(content) => content,
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(source) => {
                return Err(AppConfigError::ReadAuthFile {
                    path: path.to_owned(),
                    source,
                });
            }
        };
        let raw: RawAuthFile =
            serde_json::from_str(&content).map_err(|_source| AppConfigError::ParseAuthFile {
                path: path.to_owned(),
            })?;

        let openai = raw
            .openai
            .and_then(RawAuthCredential::into_openai_api_key)
            .map(|entry| parse_openai_entry(path, entry))
            .transpose()?
            .map(AuthFileCredential::ApiKey);

        Ok(Self { openai })
    }

    /// Returns the loaded `OpenAI` credential, when present and supported.
    #[must_use]
    pub fn openai(&self) -> Option<&AuthFileCredential> {
        self.openai.as_ref()
    }

    /// Consumes the auth file and returns the `OpenAI` auth entry.
    #[must_use]
    pub fn into_openai(self) -> Option<OpenAiAuthFileEntry> {
        self.openai.map(|AuthFileCredential::ApiKey(entry)| entry)
    }

    /// Saves an `OpenAI` API key credential to the auth JSON file.
    ///
    /// # Errors
    ///
    /// Returns an error when the existing auth file cannot be read or parsed,
    /// or when the updated file cannot be safely written.
    pub fn save_openai_api_key(
        path: impl AsRef<Path>,
        key: impl Into<String>,
        base_url: Option<Url>,
    ) -> Result<(), AppConfigError> {
        let path = path.as_ref();
        let mut raw = load_raw_auth_file(path)?;
        raw.insert(
            "openai".to_owned(),
            openai_api_key_value(key.into(), base_url),
        );
        write_json_file(path, &Value::Object(raw))
    }

    /// Removes the stored `OpenAI` credential from the auth JSON file.
    ///
    /// # Errors
    ///
    /// Returns an error when the existing auth file cannot be read or parsed,
    /// or when the updated file cannot be safely written.
    pub fn remove_openai(path: impl AsRef<Path>) -> Result<(), AppConfigError> {
        let path = path.as_ref();
        let mut raw = load_raw_auth_file(path)?;
        raw.remove("openai");
        write_json_file(path, &Value::Object(raw))
    }
}

fn load_raw_auth_file(path: &Path) -> Result<Map<String, Value>, AppConfigError> {
    let content = match fs::read_to_string(path) {
        Ok(content) => content,
        Err(err) if auth_file_missing_or_blocked_by_parent_file(&err) => return Ok(Map::new()),
        Err(source) => {
            return Err(AppConfigError::ReadAuthFile {
                path: path.to_owned(),
                source,
            });
        }
    };

    let value: Value =
        serde_json::from_str(&content).map_err(|_source| AppConfigError::ParseAuthFile {
            path: path.to_owned(),
        })?;

    match value {
        Value::Object(raw) => Ok(raw),
        _ => Err(AppConfigError::ParseAuthFile {
            path: path.to_owned(),
        }),
    }
}

fn auth_file_missing_or_blocked_by_parent_file(err: &io::Error) -> bool {
    matches!(
        err.kind(),
        io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
    )
}

fn openai_api_key_value(key: String, base_url: Option<Url>) -> Value {
    let mut openai = Map::new();
    openai.insert("type".to_owned(), Value::String("api_key".to_owned()));
    openai.insert("key".to_owned(), Value::String(key));
    if let Some(base_url) = base_url {
        openai.insert("baseUrl".to_owned(), Value::String(base_url.to_string()));
    }
    Value::Object(openai)
}

#[derive(Debug, Deserialize)]
struct RawAuthFile {
    openai: Option<RawAuthCredential>,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type")]
enum RawAuthCredential {
    #[serde(rename = "api_key")]
    ApiKey {
        key: String,
        #[serde(rename = "baseUrl")]
        base_url: Option<String>,
    },
    #[serde(other)]
    Unsupported,
}

impl RawAuthCredential {
    fn into_openai_api_key(self) -> Option<RawOpenAiApiKey> {
        match self {
            Self::ApiKey { key, base_url } => Some(RawOpenAiApiKey { key, base_url }),
            Self::Unsupported => None,
        }
    }
}

struct RawOpenAiApiKey {
    key: String,
    base_url: Option<String>,
}

fn parse_openai_entry(
    path: &Path,
    raw: RawOpenAiApiKey,
) -> Result<OpenAiAuthFileEntry, AppConfigError> {
    let base_url = raw
        .base_url
        .map(|base_url| {
            Url::parse(&base_url).map_err(|source| AppConfigError::InvalidAuthBaseUrl {
                path: path.to_owned(),
                source,
            })
        })
        .transpose()?;

    Ok(OpenAiAuthFileEntry {
        api_key: SecretString::new(raw.key),
        base_url,
    })
}
