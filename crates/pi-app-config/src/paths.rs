use std::borrow::Borrow;
use std::collections::BTreeMap;
use std::env::VarError;
use std::path::{Path, PathBuf};

use crate::AppConfigError;

const HOME: &str = "HOME";
const PI_CODING_AGENT_DIR: &str = "PI_CODING_AGENT_DIR";
const PI_CODING_AGENT_SESSION_DIR: &str = "PI_CODING_AGENT_SESSION_DIR";

/// Testable environment source for path configuration.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PathEnv {
    values: BTreeMap<String, String>,
}

impl PathEnv {
    /// Creates a path environment from key-value pairs.
    pub fn from_map<K, V, M>(map: M) -> Self
    where
        K: Borrow<str>,
        V: AsRef<str>,
        M: IntoIterator<Item = (K, V)>,
    {
        Self {
            values: map
                .into_iter()
                .map(|(key, value)| (key.borrow().to_owned(), value.as_ref().to_owned()))
                .collect(),
        }
    }

    /// Creates a path environment from the current process environment.
    #[must_use]
    pub fn process() -> Self {
        Self {
            values: process_values(|name| std::env::var(name)),
        }
    }

    pub(crate) fn home(&self) -> Option<&str> {
        self.get(HOME)
    }

    fn get(&self, name: &str) -> Option<&str> {
        self.values.get(name).map(String::as_str)
    }
}

/// Resolved application paths for the headless agent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentPaths {
    agent_dir: PathBuf,
    auth_path: PathBuf,
    settings_path: PathBuf,
    sessions_dir: PathBuf,
}

impl AgentPaths {
    /// Resolves agent paths from a path environment.
    ///
    /// # Errors
    ///
    /// Returns an error when neither `PI_CODING_AGENT_DIR` nor `HOME` is set.
    pub fn from_env(env: &PathEnv) -> Result<Self, AppConfigError> {
        let home = env.get(HOME);
        let agent_dir = match env.get(PI_CODING_AGENT_DIR) {
            Some(agent_dir) if !agent_dir.trim().is_empty() => expand_tilde(agent_dir, home),
            _ => {
                let home = home.ok_or(AppConfigError::MissingHome)?;
                Path::new(home).join(".pi").join("agent")
            }
        };
        let sessions_dir = env
            .get(PI_CODING_AGENT_SESSION_DIR)
            .filter(|value| !value.trim().is_empty())
            .map_or_else(
                || agent_dir.join("sessions"),
                |value| expand_tilde(value, home),
            );

        Ok(Self {
            auth_path: agent_dir.join("auth.json"),
            settings_path: agent_dir.join("settings.json"),
            agent_dir,
            sessions_dir,
        })
    }

    /// Returns the resolved agent directory.
    #[must_use]
    pub fn agent_dir(&self) -> &Path {
        &self.agent_dir
    }

    /// Returns the resolved auth file path.
    #[must_use]
    pub fn auth_path(&self) -> &Path {
        &self.auth_path
    }

    /// Returns the resolved settings file path.
    #[must_use]
    pub fn settings_path(&self) -> &Path {
        &self.settings_path
    }

    /// Returns the resolved sessions directory.
    #[must_use]
    pub fn sessions_dir(&self) -> &Path {
        &self.sessions_dir
    }
}

pub(crate) fn expand_tilde(path: &str, home: Option<&str>) -> PathBuf {
    if path == "~" {
        return home.map_or_else(|| PathBuf::from(path), PathBuf::from);
    }

    path.strip_prefix("~/").map_or_else(
        || PathBuf::from(path),
        |suffix| {
            home.map_or_else(
                || PathBuf::from(path),
                |home| Path::new(home).join(suffix.trim_start_matches('/')),
            )
        },
    )
}

fn process_values(
    mut var: impl FnMut(&str) -> Result<String, VarError>,
) -> BTreeMap<String, String> {
    [HOME, PI_CODING_AGENT_DIR, PI_CODING_AGENT_SESSION_DIR]
        .into_iter()
        .filter_map(|name| var(name).ok().map(|value| (name.to_owned(), value)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{HOME, PI_CODING_AGENT_DIR, PI_CODING_AGENT_SESSION_DIR, process_values};

    #[test]
    fn process_values_reads_only_known_unicode_path_keys() {
        let requested = std::cell::RefCell::new(Vec::new());
        let values = process_values(|name| {
            requested.borrow_mut().push(name.to_owned());
            match name {
                HOME => Ok("/tmp/home".to_owned()),
                PI_CODING_AGENT_DIR => Ok("/tmp/agent".to_owned()),
                PI_CODING_AGENT_SESSION_DIR => Err(std::env::VarError::NotPresent),
                _ => unreachable!("unexpected env key {name}"),
            }
        });

        assert_eq!(
            requested.into_inner(),
            [HOME, PI_CODING_AGENT_DIR, PI_CODING_AGENT_SESSION_DIR]
        );
        assert_eq!(values.get(HOME).map(String::as_str), Some("/tmp/home"));
        assert_eq!(
            values.get(PI_CODING_AGENT_DIR).map(String::as_str),
            Some("/tmp/agent")
        );
        assert_eq!(values.get(PI_CODING_AGENT_SESSION_DIR), None);
    }
}
