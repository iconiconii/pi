use pi_ai_types::model::{ModelId, ThinkingLevel};
use pi_ai_types::runtime::RuntimeEvent;
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RpcCommand {
    Prompt {
        #[serde(skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        message: String,
    },
    GetState {
        #[serde(skip_serializing_if = "Option::is_none")]
        id: Option<String>,
    },
    Abort {
        #[serde(skip_serializing_if = "Option::is_none")]
        id: Option<String>,
    },
    GetTree {
        #[serde(skip_serializing_if = "Option::is_none")]
        id: Option<String>,
    },
    SwitchLeaf {
        #[serde(skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        #[serde(rename = "entryId")]
        entry_id: String,
    },
    Compact {
        #[serde(skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        instructions: Option<String>,
    },
    Shutdown {
        #[serde(skip_serializing_if = "Option::is_none")]
        id: Option<String>,
    },
}

impl RpcCommand {
    #[must_use]
    pub const fn id(&self) -> Option<&String> {
        match self {
            Self::Prompt { id, .. }
            | Self::GetState { id }
            | Self::Abort { id }
            | Self::GetTree { id }
            | Self::SwitchLeaf { id, .. }
            | Self::Compact { id, .. }
            | Self::Shutdown { id } => id.as_ref(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum RpcOutput {
    Ready {
        protocol: String,
    },
    Event {
        id: Option<String>,
        event: RuntimeEvent,
    },
    Response(RpcResponse),
}

impl Serialize for RpcOutput {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        match self {
            Self::Ready { protocol } => RpcOutputWire::Ready {
                protocol: protocol.clone(),
            },
            Self::Event { id, event } => RpcOutputWire::Event {
                id: id.clone(),
                event: event.clone(),
            },
            Self::Response(response) => RpcOutputWire::Response {
                response: response.clone(),
            },
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for RpcOutput {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        match RpcOutputWire::deserialize(deserializer)? {
            RpcOutputWire::Ready { protocol } => Ok(Self::Ready { protocol }),
            RpcOutputWire::Event { id, event } => Ok(Self::Event { id, event }),
            RpcOutputWire::Response { response } => Ok(Self::Response(response)),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum RpcOutputWire {
    Ready {
        protocol: String,
    },
    Event {
        #[serde(skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        event: RuntimeEvent,
    },
    Response {
        #[serde(flatten)]
        response: RpcResponse,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct RpcResponse {
    pub id: Option<String>,
    pub body: RpcResponseBody,
}

impl RpcResponse {
    #[must_use]
    pub const fn success(id: Option<String>, result: RpcResponseResult) -> Self {
        Self {
            id,
            body: RpcResponseBody::Success { result },
        }
    }

    #[must_use]
    pub const fn error(id: Option<String>, error: RpcError) -> Self {
        Self {
            id,
            body: RpcResponseBody::Error { error },
        }
    }
}

impl Serialize for RpcResponse {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let wire = match &self.body {
            RpcResponseBody::Success { result } => RpcResponseWire {
                id: self.id.clone(),
                success: true,
                result: Some(result.clone()),
                error: None,
            },
            RpcResponseBody::Error { error } => RpcResponseWire {
                id: self.id.clone(),
                success: false,
                result: None,
                error: Some(error.clone()),
            },
        };

        wire.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for RpcResponse {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let wire = RpcResponseWire::deserialize(deserializer)?;

        match (wire.success, wire.result, wire.error) {
            (true, Some(result), None) => Ok(Self::success(wire.id, result)),
            (false, None, Some(error)) => Ok(Self::error(wire.id, error)),
            (true, _, _) => Err(de::Error::custom(
                "success response requires result and must not include error",
            )),
            (false, _, _) => Err(de::Error::custom(
                "error response requires error and must not include result",
            )),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum RpcResponseBody {
    Success { result: RpcResponseResult },
    Error { error: RpcError },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct RpcResponseWire {
    #[serde(skip_serializing_if = "Option::is_none")]
    id: Option<String>,
    success: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    result: Option<RpcResponseResult>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<RpcError>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RpcResponseResult {
    Prompt {
        #[serde(rename = "sessionId")]
        session_id: String,
    },
    State {
        state: Box<RpcSessionState>,
    },
    Abort {},
    Tree {
        rows: Vec<RpcTreeRow>,
    },
    SwitchLeaf {},
    Compacted {
        #[serde(rename = "entryId")]
        entry_id: String,
        #[serde(rename = "firstKeptEntryId")]
        first_kept_entry_id: String,
        #[serde(rename = "tokensBefore")]
        tokens_before: u64,
    },
    Shutdown {},
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RpcPromptResult {
    #[serde(rename = "sessionId")]
    pub session_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RpcSessionState {
    #[serde(rename = "sessionId")]
    pub session_id: String,
    pub model: ModelId,
    #[serde(rename = "thinkingLevel")]
    pub thinking_level: ThinkingLevel,
    #[serde(rename = "messageCount")]
    pub message_count: usize,
    #[serde(
        rename = "protocolVersion",
        skip_serializing_if = "Option::is_none",
        default
    )]
    pub protocol_version: Option<String>,
    #[serde(
        rename = "sessionPath",
        skip_serializing_if = "Option::is_none",
        default
    )]
    pub session_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub cwd: Option<String>,
    #[serde(
        rename = "providerId",
        skip_serializing_if = "Option::is_none",
        default
    )]
    pub provider_id: Option<String>,
    #[serde(rename = "modelId", skip_serializing_if = "Option::is_none", default)]
    pub model_id: Option<String>,
    #[serde(rename = "toolNames", skip_serializing_if = "Vec::is_empty", default)]
    pub tool_names: Vec<String>,
    #[serde(
        rename = "activePrompt",
        skip_serializing_if = "Option::is_none",
        default
    )]
    pub active_prompt: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RpcTreeRowKind {
    Message,
    Compaction,
    BranchSummary,
    Label,
    ModelChange,
    ThinkingLevelChange,
    SessionInfo,
    Custom,
    CustomMessage,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RpcTreeRow {
    pub entry_id: String,
    pub parent_id: Option<String>,
    pub depth: usize,
    pub kind: RpcTreeRowKind,
    pub label: Option<String>,
    pub timestamp: String,
    pub on_active_path: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RpcCompactedResult {
    pub entry_id: String,
    pub first_kept_entry_id: String,
    pub tokens_before: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, Serialize, Deserialize)]
#[error("{message}")]
pub struct RpcError {
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
}

impl RpcError {
    #[must_use]
    pub fn coded(message: impl Into<String>, code: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            code: Some(code.into()),
        }
    }
}
