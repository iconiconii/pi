use pi_ai_types::model::{ModelId, ProviderId};
use thiserror::Error;

use crate::resolver::RequiredCapability;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ModelResolverError {
    #[error("invalid model identifier")]
    InvalidModelId { input: String },

    #[error("unknown provider {}", provider.0)]
    UnknownProvider { provider: ProviderId },

    #[error("unknown model {}/{}", model.provider.0, model.id)]
    UnknownModel { model: ModelId },

    #[error("unsupported model capability")]
    UnsupportedCapability {
        model: ModelId,
        capability: RequiredCapability,
    },
}
