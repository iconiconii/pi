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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelCatalogEntry {
    pub model: ModelId,
    pub display_name: String,
    pub capabilities: ModelCapabilities,
    pub source: ModelCatalogSource,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelCatalogSource {
    Builtin,
}

impl ModelCatalogSource {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Builtin => "builtin",
        }
    }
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

    #[must_use]
    pub fn list_models(&self) -> Vec<ModelCatalogEntry> {
        let provider = ProviderId(OPENAI_PROVIDER.into());

        if self.registry.get(&provider).is_err() {
            return Vec::new();
        }

        openai_model_catalog()
            .into_iter()
            .map(|metadata| ModelCatalogEntry {
                model: ModelId {
                    provider: provider.clone(),
                    id: metadata.id.into(),
                },
                display_name: metadata.display_name.into(),
                capabilities: metadata.capabilities,
                source: ModelCatalogSource::Builtin,
            })
            .collect()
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
    openai_model_catalog()
        .into_iter()
        .find(|metadata| metadata.id == model)
        .map(|metadata| metadata.capabilities)
}

#[derive(Clone, Copy)]
struct StaticModelMetadata {
    id: &'static str,
    display_name: &'static str,
    capabilities: ModelCapabilities,
}

fn openai_model_catalog() -> [StaticModelMetadata; 4] {
    [
        StaticModelMetadata {
            id: "gpt-5",
            display_name: "GPT-5",
            capabilities: ModelCapabilities {
                tools: true,
                vision: true,
                thinking: Some(ThinkingLevel::High),
                json_output: true,
            },
        },
        StaticModelMetadata {
            id: "gpt-5-mini",
            display_name: "GPT-5 Mini",
            capabilities: ModelCapabilities {
                tools: true,
                vision: true,
                thinking: Some(ThinkingLevel::Medium),
                json_output: true,
            },
        },
        StaticModelMetadata {
            id: "gpt-5-nano",
            display_name: "GPT-5 Nano",
            capabilities: ModelCapabilities {
                tools: true,
                vision: true,
                thinking: Some(ThinkingLevel::Low),
                json_output: true,
            },
        },
        StaticModelMetadata {
            id: "text-embedding-3-small",
            display_name: "Text Embedding 3 Small",
            capabilities: ModelCapabilities {
                tools: false,
                vision: false,
                thinking: None,
                json_output: false,
            },
        },
    ]
}
