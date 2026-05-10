use std::collections::HashMap;

use pi_ai_provider::{ProviderClient, ProviderError};
use pi_ai_types::model::ProviderId;
use pi_auth_config::{AuthConfigError, EnvProvider, OpenAiAuth};
use pi_provider_openai::OpenAiProvider;
use thiserror::Error;

const OPENAI_PROVIDER: &str = "openai";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum ProviderCapability {
    Streaming = 1,
    Tools = 1 << 1,
    Vision = 1 << 2,
    Thinking = 1 << 3,
    JsonOutput = 1 << 4,
}

impl ProviderCapability {
    const fn bit(self) -> u8 {
        self as u8
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProviderCapabilities {
    mask: u8,
}

impl ProviderCapabilities {
    #[must_use]
    pub fn new(capabilities: impl IntoIterator<Item = ProviderCapability>) -> Self {
        let mask = capabilities
            .into_iter()
            .fold(0, |mask, capability| mask | capability.bit());

        Self { mask }
    }

    #[must_use]
    pub const fn supports(&self, capability: ProviderCapability) -> bool {
        self.mask & capability.bit() != 0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderDescriptor {
    pub id: ProviderId,
    pub capabilities: ProviderCapabilities,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ProviderRegistryError {
    #[error("unknown provider")]
    UnknownProvider { provider: ProviderId },
}

#[derive(Debug, Clone)]
pub struct ProviderRegistry {
    providers: HashMap<ProviderId, ProviderDescriptor>,
}

impl ProviderRegistry {
    #[must_use]
    pub fn builtin() -> Self {
        let openai = ProviderDescriptor {
            id: ProviderId(OPENAI_PROVIDER.into()),
            capabilities: ProviderCapabilities::new([
                ProviderCapability::Streaming,
                ProviderCapability::Tools,
                ProviderCapability::Vision,
                ProviderCapability::Thinking,
                ProviderCapability::JsonOutput,
            ]),
        };
        let providers = HashMap::from([(openai.id.clone(), openai)]);

        Self { providers }
    }

    /// Returns a registered provider descriptor.
    ///
    /// # Errors
    ///
    /// Returns [`ProviderRegistryError::UnknownProvider`] when the provider ID
    /// is not registered.
    pub fn get(&self, provider: &ProviderId) -> Result<&ProviderDescriptor, ProviderRegistryError> {
        self.providers
            .get(provider)
            .ok_or_else(|| ProviderRegistryError::UnknownProvider {
                provider: provider.clone(),
            })
    }

    /// Constructs an `OpenAI` provider client from environment-backed auth.
    ///
    /// # Errors
    ///
    /// Returns [`ProviderError::MissingAuth`] when `OPENAI_API_KEY` is absent.
    /// Returns [`ProviderError::InvalidRequest`] when `OPENAI_BASE_URL` is
    /// present but invalid.
    pub fn openai_client_from_env(
        &self,
        env: &impl EnvProvider,
    ) -> Result<Box<dyn ProviderClient>, ProviderError> {
        self.get(&ProviderId(OPENAI_PROVIDER.into()))
            .map_err(provider_error_from_registry)?;

        let auth = OpenAiAuth::from_env(env).map_err(|error| provider_error_from_auth(&error))?;

        Ok(Box::new(OpenAiProvider::new(auth)))
    }
}

fn provider_error_from_registry(error: ProviderRegistryError) -> ProviderError {
    match error {
        ProviderRegistryError::UnknownProvider { provider } => ProviderError::InvalidRequest {
            message: format!("unknown provider {}", provider.0),
        },
    }
}

fn provider_error_from_auth(error: &AuthConfigError) -> ProviderError {
    match error {
        AuthConfigError::MissingEnv { name } => ProviderError::MissingAuth {
            message: format!("missing required environment variable {name}"),
        },
        AuthConfigError::InvalidBaseUrl { name, source } => ProviderError::InvalidRequest {
            message: format!("invalid URL in environment variable {name}: {source}"),
        },
    }
}
