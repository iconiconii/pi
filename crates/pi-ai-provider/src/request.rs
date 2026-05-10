use serde::{Deserialize, Serialize};

use pi_ai_types::{
    message::AiMessage,
    model::{ModelId, ThinkingLevel},
    tool::ToolDefinition,
};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProviderRequest {
    pub model: ModelId,
    pub messages: Vec<AiMessage>,
    #[serde(default)]
    pub tools: Vec<ToolDefinition>,
    #[serde(rename = "thinkingLevel", skip_serializing_if = "Option::is_none")]
    pub thinking_level: Option<ThinkingLevel>,
}
