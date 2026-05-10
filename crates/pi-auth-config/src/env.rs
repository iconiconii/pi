use std::borrow::Borrow;
use std::collections::{BTreeMap, HashMap};

use crate::{AuthConfigError, SecretString};
use url::Url;

const OPENAI_API_KEY: &str = "OPENAI_API_KEY";
const OPENAI_BASE_URL: &str = "OPENAI_BASE_URL";

/// Testable environment source for auth configuration.
pub trait EnvProvider {
    /// Returns the value for an environment variable.
    fn get(&self, name: &str) -> Option<String>;
}

impl<K, V> EnvProvider for BTreeMap<K, V>
where
    K: Borrow<str> + Ord,
    V: AsRef<str>,
{
    fn get(&self, name: &str) -> Option<String> {
        self.get(name).map(|value| value.as_ref().to_owned())
    }
}

impl<K, V, S> EnvProvider for HashMap<K, V, S>
where
    K: Borrow<str> + Eq + std::hash::Hash,
    V: AsRef<str>,
    S: std::hash::BuildHasher,
{
    fn get(&self, name: &str) -> Option<String> {
        self.get(name).map(|value| value.as_ref().to_owned())
    }
}

/// Process-global environment source for production callers.
#[derive(Debug, Clone, Copy, Default)]
pub struct ProcessEnv;

impl EnvProvider for ProcessEnv {
    fn get(&self, name: &str) -> Option<String> {
        std::env::var(name).ok()
    }
}

/// `OpenAI` authentication configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenAiAuth {
    pub api_key: SecretString,
    pub base_url: Option<Url>,
}

impl OpenAiAuth {
    /// Reads `OpenAI` authentication settings from an environment provider.
    ///
    /// # Errors
    ///
    /// Returns an error when `OPENAI_API_KEY` is missing or when
    /// `OPENAI_BASE_URL` is present but cannot be parsed as a URL.
    pub fn from_env(env: &impl EnvProvider) -> Result<Self, AuthConfigError> {
        let api_key = env
            .get(OPENAI_API_KEY)
            .filter(|value| !value.trim().is_empty())
            .ok_or(AuthConfigError::MissingEnv {
                name: OPENAI_API_KEY,
            })?;

        let base_url = env
            .get(OPENAI_BASE_URL)
            .map(|value| {
                Url::parse(&value).map_err(|source| AuthConfigError::InvalidBaseUrl {
                    name: OPENAI_BASE_URL,
                    source,
                })
            })
            .transpose()?;

        Ok(Self {
            api_key: SecretString::new(api_key),
            base_url,
        })
    }
}
