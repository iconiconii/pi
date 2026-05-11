use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::AppConfigError;
use crate::paths::{PathEnv, expand_tilde};

/// Phase 3 settings used by the headless runtime.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HeadlessSettings {
    pub default_provider: Option<String>,
    pub default_model: Option<String>,
    pub default_thinking_level: Option<String>,
    pub session_dir: Option<PathBuf>,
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
            },
        })
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawSettingsFile {
    default_provider: Option<String>,
    default_model: Option<String>,
    default_thinking_level: Option<String>,
    session_dir: Option<String>,
}
