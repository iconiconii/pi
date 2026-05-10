use serde::{Deserialize, Serialize};

use crate::{content::AssistantContentPart, tool::ToolCall, usage::Usage};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AiStreamEvent {
    TextDelta {
        text: String,
    },
    ThinkingDelta {
        text: String,
    },
    Content {
        content: Vec<AssistantContentPart>,
    },
    ToolCall(ToolCall),
    Usage {
        usage: Usage,
    },
    Stop {
        #[serde(rename = "stopReason")]
        reason: StopReason,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum StopReason {
    #[serde(rename = "stop")]
    Stop,
    #[serde(rename = "length")]
    Length,
    #[serde(rename = "toolUse")]
    ToolUse,
    #[serde(rename = "error")]
    Error,
    #[serde(rename = "aborted")]
    Aborted,
}
