use pi_ai_types::model::{ModelCapabilities, ModelId, ProviderId, ThinkingLevel};
use pi_provider_registry::{ProviderRegistry, ProviderRegistryError};

use crate::ModelResolverError;

const OPENAI_PROVIDER: &str = "openai";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RequiredCapability {
    Tools,
    Vision,
    Thinking,
    JsonOutput,
}

#[derive(Debug, Clone)]
pub struct ModelResolver {
    registry: ProviderRegistry,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedModel {
    pub model: ModelId,
    pub capabilities: ModelCapabilities,
}

impl ModelResolver {
    #[must_use]
    pub const fn new(registry: ProviderRegistry) -> Self {
        Self { registry }
    }

    /// Resolves a `provider/model` identifier.
    ///
    /// # Errors
    ///
    /// Returns [`ModelResolverError::InvalidModelId`] when the identifier is
    /// malformed, [`ModelResolverError::UnknownProvider`] when the provider is
    /// not registered, or [`ModelResolverError::UnknownModel`] when the model is
    /// not in static metadata.
    pub fn resolve(&self, model: &str) -> Result<ResolvedModel, ModelResolverError> {
        self.resolve_model(parse_model_id(model)?)
    }

    /// Resolves a structured model ID.
    ///
    /// # Errors
    ///
    /// Returns [`ModelResolverError::UnknownProvider`] when the provider is not
    /// registered, or [`ModelResolverError::UnknownModel`] when the model is not
    /// in static metadata.
    pub fn resolve_model(&self, model: ModelId) -> Result<ResolvedModel, ModelResolverError> {
        self.registry
            .get(&model.provider)
            .map_err(model_error_from_registry)?;

        let capabilities =
            static_model_capabilities(&model).ok_or_else(|| ModelResolverError::UnknownModel {
                model: model.clone(),
            })?;

        Ok(ResolvedModel {
            model,
            capabilities,
        })
    }

    /// Resolves a model and validates request-level capability requirements.
    ///
    /// # Errors
    ///
    /// Returns resolver errors from model resolution, or
    /// [`ModelResolverError::UnsupportedCapability`] when tools are required by
    /// the request but unsupported by the selected model.
    pub fn resolve_for_request(
        &self,
        model: ModelId,
        required_capabilities: impl IntoIterator<Item = RequiredCapability>,
    ) -> Result<ResolvedModel, ModelResolverError> {
        let resolved = self.resolve_model(model)?;
        self.validate_capabilities(&resolved, required_capabilities)?;

        Ok(resolved)
    }

    /// Validates whether a resolved model can satisfy required capabilities.
    ///
    /// # Errors
    ///
    /// Returns [`ModelResolverError::UnsupportedCapability`] when tools are
    /// required but the model lacks tool support.
    pub fn validate_capabilities(
        &self,
        resolved: &ResolvedModel,
        required_capabilities: impl IntoIterator<Item = RequiredCapability>,
    ) -> Result<(), ModelResolverError> {
        for capability in required_capabilities {
            if !capability.is_supported_by(resolved.capabilities) {
                return Err(ModelResolverError::UnsupportedCapability {
                    model: resolved.model.clone(),
                    capability,
                });
            }
        }

        Ok(())
    }
}

impl RequiredCapability {
    const fn is_supported_by(self, capabilities: ModelCapabilities) -> bool {
        match self {
            Self::Tools => capabilities.tools,
            Self::Vision => capabilities.vision,
            Self::Thinking => capabilities.thinking.is_some(),
            Self::JsonOutput => capabilities.json_output,
        }
    }
}

fn parse_model_id(input: &str) -> Result<ModelId, ModelResolverError> {
    let Some((provider, id)) = input.split_once('/') else {
        return Err(ModelResolverError::InvalidModelId {
            input: input.into(),
        });
    };

    if provider.is_empty() || id.is_empty() || id.contains('/') {
        return Err(ModelResolverError::InvalidModelId {
            input: input.into(),
        });
    }

    Ok(ModelId {
        provider: ProviderId(provider.into()),
        id: id.into(),
    })
}

fn model_error_from_registry(error: ProviderRegistryError) -> ModelResolverError {
    match error {
        ProviderRegistryError::UnknownProvider { provider } => {
            ModelResolverError::UnknownProvider { provider }
        }
    }
}

fn static_model_capabilities(model: &ModelId) -> Option<ModelCapabilities> {
    if model.provider.0 != OPENAI_PROVIDER {
        return None;
    }

    openai_model_capabilities(&model.id)
}

fn openai_model_capabilities(model: &str) -> Option<ModelCapabilities> {
    match model {
        "gpt-5" => Some(ModelCapabilities {
            tools: true,
            vision: true,
            thinking: Some(ThinkingLevel::High),
            json_output: true,
        }),
        "gpt-5-mini" => Some(ModelCapabilities {
            tools: true,
            vision: true,
            thinking: Some(ThinkingLevel::Medium),
            json_output: true,
        }),
        "gpt-5-nano" => Some(ModelCapabilities {
            tools: true,
            vision: true,
            thinking: Some(ThinkingLevel::Low),
            json_output: true,
        }),
        "text-embedding-3-small" => Some(ModelCapabilities {
            tools: false,
            vision: false,
            thinking: None,
            json_output: false,
        }),
        _ => None,
    }
}
