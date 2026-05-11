use serde::Serialize;
use serde_json::Value;

#[derive(Debug, Serialize)]
pub(crate) struct ResponsesRequest {
    pub(crate) model: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) instructions: Option<String>,
    pub(crate) input: Vec<ResponseInputItem>,
    pub(crate) stream: bool,
    pub(crate) store: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) tools: Vec<ResponseTool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) reasoning: Option<ResponseReasoning>,
}

#[derive(Debug, Serialize)]
#[serde(untagged)]
pub(crate) enum ResponseInputItem {
    UserMessage(ResponseUserMessage),
    AssistantMessage(ResponseAssistantMessage),
    FunctionCall(ResponseFunctionCall),
    FunctionCallOutput(ResponseFunctionCallOutput),
}

#[derive(Debug, Serialize)]
pub(crate) struct ResponseUserMessage {
    pub(crate) role: &'static str,
    pub(crate) content: Vec<ResponseInputContent>,
}

#[derive(Debug, Serialize)]
#[serde(tag = "type")]
pub(crate) enum ResponseInputContent {
    #[serde(rename = "input_text")]
    Text { text: String },
    #[serde(rename = "input_image")]
    Image {
        detail: &'static str,
        image_url: String,
    },
}

#[derive(Debug, Serialize)]
pub(crate) struct ResponseAssistantMessage {
    #[serde(rename = "type")]
    pub(crate) item_type: &'static str,
    pub(crate) role: &'static str,
    pub(crate) content: Vec<ResponseOutputContent>,
    pub(crate) status: &'static str,
}

#[derive(Debug, Serialize)]
#[serde(tag = "type")]
pub(crate) enum ResponseOutputContent {
    #[serde(rename = "output_text")]
    Text {
        text: String,
        annotations: Vec<Value>,
    },
}

#[derive(Debug, Serialize)]
pub(crate) struct ResponseFunctionCall {
    #[serde(rename = "type")]
    pub(crate) item_type: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) id: Option<String>,
    pub(crate) call_id: String,
    pub(crate) name: String,
    pub(crate) arguments: String,
}

#[derive(Debug, Serialize)]
pub(crate) struct ResponseFunctionCallOutput {
    #[serde(rename = "type")]
    pub(crate) item_type: &'static str,
    pub(crate) call_id: String,
    pub(crate) output: String,
}

#[derive(Debug, Serialize)]
pub(crate) struct ResponseTool {
    #[serde(rename = "type")]
    pub(crate) tool_type: &'static str,
    pub(crate) name: String,
    pub(crate) description: String,
    pub(crate) parameters: Value,
    pub(crate) strict: bool,
}

#[derive(Debug, Serialize)]
pub(crate) struct ResponseReasoning {
    pub(crate) effort: &'static str,
}
