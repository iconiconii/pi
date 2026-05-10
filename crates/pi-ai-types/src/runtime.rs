use serde::{Deserialize, Serialize};

use crate::{
    content::AssistantContentPart,
    stream::StopReason,
    tool::{ToolCall, ToolResult},
};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RuntimeEvent {
    AssistantText { text: String },
    AssistantThinking { text: String },
    AssistantContent { content: Vec<AssistantContentPart> },
    ToolCall { call: ToolCall },
    ToolResult { result: ToolResult },
    Stop { reason: StopReason },
}
