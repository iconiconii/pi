use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::{Map, Value};

use crate::AppConfigError;
use crate::paths::{PathEnv, expand_tilde};
use crate::safe_write::write_json_file;

/// Phase 3 settings used by the headless runtime.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HeadlessSettings {
    pub default_provider: Option<String>,
    pub default_model: Option<String>,
    pub default_thinking_level: Option<String>,
    pub session_dir: Option<PathBuf>,
    pub compaction: CompactionSettingsFile,
}

/// Narrow compaction settings subset loaded from settings.json.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CompactionSettingsFile {
    pub enabled: Option<bool>,
    pub reserve_tokens: Option<u64>,
    pub keep_recent_tokens: Option<u64>,
}

/// Loaded settings file containing the headless settings subset.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SettingsFile {
    pub headless: HeadlessSettings,
}

impl SettingsFile {
    /// Loads settings from a JSON file.
    ///
    /// # Errors
    ///
    /// Returns an error when the settings file exists but cannot be read or
    /// parsed.
    pub fn load(path: impl AsRef<Path>) -> Result<Self, AppConfigError> {
        Self::load_with_env(path, &PathEnv::process())
    }

    /// Loads settings from a JSON file using an injected path environment.
    ///
    /// # Errors
    ///
    /// Returns an error when the settings file exists but cannot be read or
    /// parsed.
    pub fn load_with_env(path: impl AsRef<Path>, env: &PathEnv) -> Result<Self, AppConfigError> {
        let path = path.as_ref();
        let content = match fs::read_to_string(path) {
            Ok(content) => content,
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(source) => {
                return Err(AppConfigError::ReadSettings {
                    path: path.to_owned(),
                    source,
                });
            }
        };
        let raw: RawSettingsFile =
            serde_json::from_str(&content).map_err(|source| AppConfigError::ParseSettings {
                path: path.to_owned(),
                source,
            })?;

        Ok(Self {
            headless: HeadlessSettings {
                default_provider: raw.default_provider,
                default_model: raw.default_model,
                default_thinking_level: raw.default_thinking_level,
                session_dir: raw
                    .session_dir
                    .map(|session_dir| expand_tilde(&session_dir, env.home())),
                compaction: CompactionSettingsFile {
                    enabled: raw.compaction.enabled,
                    reserve_tokens: raw.compaction.reserve_tokens,
                    keep_recent_tokens: raw.compaction.keep_recent_tokens,
                },
            },
        })
    }

    /// Updates default provider/model settings while preserving unrelated keys.
    ///
    /// # Errors
    ///
    /// Returns an error when the settings file cannot be read, parsed, or
    /// written.
    pub fn update_defaults(
        path: impl AsRef<Path>,
        provider: Option<&str>,
        model: Option<&str>,
    ) -> Result<(), AppConfigError> {
        let path = path.as_ref();
        let mut value = match fs::read_to_string(path) {
            Ok(content) => {
                serde_json::from_str(&content).map_err(|source| AppConfigError::ParseSettings {
                    path: path.to_owned(),
                    source,
                })?
            }
            Err(err) if err.kind() == io::ErrorKind::NotFound => Value::Object(Map::new()),
            Err(source) => {
                return Err(AppConfigError::ReadSettings {
                    path: path.to_owned(),
                    source,
                });
            }
        };

        let Value::Object(settings) = &mut value else {
            return Err(parse_settings_object_error(path, value));
        };
        update_optional_string(settings, "defaultProvider", provider);
        update_optional_string(settings, "defaultModel", model);
        write_json_file(path, &value)
    }
}

fn parse_settings_object_error(path: &Path, value: Value) -> AppConfigError {
    let source = serde_json::from_value::<Map<String, Value>>(value)
        .expect_err("settings JSON is not an object");
    AppConfigError::ParseSettings {
        path: path.to_owned(),
        source,
    }
}

fn update_optional_string(settings: &mut Map<String, Value>, key: &str, value: Option<&str>) {
    match value.map(str::trim).filter(|value| !value.is_empty()) {
        Some(value) => {
            settings.insert(key.to_owned(), Value::String(value.to_owned()));
        }
        None => {
            settings.remove(key);
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawSettingsFile {
    default_provider: Option<String>,
    default_model: Option<String>,
    default_thinking_level: Option<String>,
    session_dir: Option<String>,
    #[serde(default)]
    compaction: RawCompactionSettingsFile,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawCompactionSettingsFile {
    enabled: Option<bool>,
    reserve_tokens: Option<u64>,
    keep_recent_tokens: Option<u64>,
}
