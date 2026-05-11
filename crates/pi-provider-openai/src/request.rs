use pi_ai_provider::ProviderRequest;
use pi_ai_types::{
    content::{AssistantContentPart, ToolResultContentPart, UserContent, UserContentPart},
    message::{AiMessage, AssistantMessage, ToolResultMessage, UserMessage},
    model::ThinkingLevel,
    tool::{ToolCall, ToolDefinition},
};
use serde_json::{Value, to_value};
use url::Url;

use crate::{
    error::OpenAiError,
    wire::{
        ResponseAssistantMessage, ResponseFunctionCall, ResponseFunctionCallOutput,
        ResponseInputContent, ResponseInputItem, ResponseOutputContent, ResponseReasoning,
        ResponseTool, ResponseUserMessage, ResponsesRequest,
    },
};

#[allow(dead_code)]
pub(crate) fn to_openai_request(request: &ProviderRequest) -> Result<Value, OpenAiError> {
    let wire_request = ResponsesRequest {
        model: request.model.id.clone(),
        instructions: request.system_prompt.clone(),
        input: convert_messages(&request.messages)?,
        stream: true,
        store: false,
        tools: convert_tools(&request.tools),
        reasoning: convert_reasoning(request.thinking_level),
    };

    Ok(to_value(wire_request)?)
}

#[allow(dead_code)]
pub(crate) fn responses_url(base_url: &Url) -> Result<Url, OpenAiError> {
    let mut url = base_url.clone();
    url.set_query(None);
    url.set_fragment(None);

    {
        let mut segments = url
            .path_segments_mut()
            .map_err(|()| OpenAiError::InvalidUrl {
                message: format!("base URL cannot contain path segments: {base_url}"),
            })?;
        segments.pop_if_empty();
        segments.push("responses");
    }

    Ok(url)
}

fn convert_messages(messages: &[AiMessage]) -> Result<Vec<ResponseInputItem>, OpenAiError> {
    let mut input = Vec::new();

    for message in messages {
        match message {
            AiMessage::User(message) => convert_user_message(message, &mut input),
            AiMessage::Assistant(message) => convert_assistant_message(message, &mut input)?,
            AiMessage::ToolResult(message) => convert_tool_result_message(message, &mut input)?,
        }
    }

    Ok(input)
}

fn convert_user_message(message: &UserMessage, input: &mut Vec<ResponseInputItem>) {
    let content = match &message.content {
        UserContent::Text(text) => vec![ResponseInputContent::Text { text: text.clone() }],
        UserContent::Parts(parts) => parts.iter().map(convert_user_content_part).collect(),
    };

    if content.is_empty() {
        return;
    }

    input.push(ResponseInputItem::UserMessage(ResponseUserMessage {
        role: "user",
        content,
    }));
}

fn convert_user_content_part(part: &UserContentPart) -> ResponseInputContent {
    match part {
        UserContentPart::Text { text, .. } => ResponseInputContent::Text { text: text.clone() },
        UserContentPart::Image { data, mime_type } => ResponseInputContent::Image {
            detail: "auto",
            image_url: format!("data:{mime_type};base64,{data}"),
        },
    }
}

fn convert_assistant_message(
    message: &AssistantMessage,
    input: &mut Vec<ResponseInputItem>,
) -> Result<(), OpenAiError> {
    for part in &message.content {
        match part {
            AssistantContentPart::Text { text, .. } => {
                input.push(ResponseInputItem::AssistantMessage(
                    ResponseAssistantMessage {
                        item_type: "message",
                        role: "assistant",
                        content: vec![ResponseOutputContent::Text {
                            text: text.clone(),
                            annotations: Vec::new(),
                        }],
                        status: "completed",
                    },
                ));
            }
            AssistantContentPart::Thinking { .. } => {}
            AssistantContentPart::ToolCall(tool_call) => {
                input.push(ResponseInputItem::FunctionCall(convert_tool_call(
                    tool_call,
                )?));
            }
        }
    }

    Ok(())
}

fn convert_tool_call(tool_call: &ToolCall) -> Result<ResponseFunctionCall, OpenAiError> {
    let (call_id, item_id) = split_tool_call_id(&tool_call.id)?;

    Ok(ResponseFunctionCall {
        item_type: "function_call",
        id: item_id.map(str::to_owned),
        call_id: call_id.to_owned(),
        name: tool_call.name.clone(),
        arguments: serde_json::to_string(&tool_call.arguments)?,
    })
}

fn split_tool_call_id(id: &str) -> Result<(&str, Option<&str>), OpenAiError> {
    if id.is_empty() {
        return Err(OpenAiError::InvalidRequest {
            message: "tool call id cannot be empty".to_owned(),
        });
    }

    let mut parts = id.split('|');
    let call_id = parts.next().unwrap_or_default();
    let item_id = parts.next();

    if call_id.is_empty() || item_id.is_some_and(str::is_empty) || parts.next().is_some() {
        return Err(OpenAiError::InvalidRequest {
            message: format!("malformed tool call id: {id}"),
        });
    }

    Ok((call_id, item_id))
}

fn convert_tool_result_message(
    message: &ToolResultMessage,
    input: &mut Vec<ResponseInputItem>,
) -> Result<(), OpenAiError> {
    let text = message
        .content
        .iter()
        .filter_map(|part| match part {
            ToolResultContentPart::Text { text, .. } => Some(text.as_str()),
            ToolResultContentPart::Image { .. } => None,
        })
        .collect::<Vec<_>>()
        .join("\n");
    let has_image = message
        .content
        .iter()
        .any(|part| matches!(part, ToolResultContentPart::Image { .. }));
    let output = if text.is_empty() && has_image {
        "(see attached image)".to_owned()
    } else {
        text
    };
    let (call_id, _) = split_tool_call_id(&message.tool_call_id)?;

    input.push(ResponseInputItem::FunctionCallOutput(
        ResponseFunctionCallOutput {
            item_type: "function_call_output",
            call_id: call_id.to_owned(),
            output,
        },
    ));

    Ok(())
}

fn convert_tools(tools: &[ToolDefinition]) -> Vec<ResponseTool> {
    tools
        .iter()
        .map(|tool| ResponseTool {
            tool_type: "function",
            name: tool.name.clone(),
            description: tool.description.clone(),
            parameters: tool.schema.clone(),
            strict: false,
        })
        .collect()
}

fn convert_reasoning(thinking_level: Option<ThinkingLevel>) -> Option<ResponseReasoning> {
    match thinking_level {
        Some(ThinkingLevel::Minimal) => Some(ResponseReasoning { effort: "minimal" }),
        Some(ThinkingLevel::Low) => Some(ResponseReasoning { effort: "low" }),
        Some(ThinkingLevel::Medium) => Some(ResponseReasoning { effort: "medium" }),
        Some(ThinkingLevel::High) => Some(ResponseReasoning { effort: "high" }),
        Some(ThinkingLevel::Xhigh) => Some(ResponseReasoning { effort: "xhigh" }),
        Some(ThinkingLevel::Off) | None => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{responses_url, to_openai_request};
    use crate::error::OpenAiError;
    use pi_ai_provider::ProviderRequest;
    use pi_ai_types::{
        content::{AssistantContentPart, ToolResultContentPart, UserContent},
        message::{AiMessage, AssistantMessage, ToolResultMessage, UserMessage},
        model::{ModelId, ProviderId, ThinkingLevel},
        stream::StopReason,
        tool::{ToolCall, ToolDefinition},
        usage::{Usage, UsageCost},
    };
    use serde_json::{Map, Value, json};
    use url::Url;

    #[test]
    fn converts_minimal_text_user_request_to_responses_json() -> Result<(), OpenAiError> {
        let request = request_with_messages(vec![AiMessage::User(UserMessage {
            content: UserContent::Text("hello".into()),
            timestamp: 1,
        })]);

        let value = to_openai_request(&request)?;

        assert_eq!(value["model"], json!("gpt-5"));
        assert_eq!(value["stream"], json!(true));
        assert_eq!(value["store"], json!(false));
        assert_eq!(value["input"][0]["role"], json!("user"));
        assert_eq!(
            value["input"][0]["content"],
            json!([{ "type": "input_text", "text": "hello" }])
        );
        assert!(value.get("tools").is_none());
        assert!(value.get("instructions").is_none());
        assert!(value.get("reasoning").is_none());

        Ok(())
    }

    #[test]
    fn serializes_system_prompt_as_responses_instructions() -> Result<(), OpenAiError> {
        let mut request = request_with_messages(vec![AiMessage::User(UserMessage {
            content: UserContent::Text("hello".into()),
            timestamp: 1,
        })]);
        request.system_prompt = Some("Answer tersely.".into());

        let value = to_openai_request(&request)?;

        assert_eq!(value["instructions"], json!("Answer tersely."));
        assert_eq!(value["input"][0]["role"], json!("user"));

        Ok(())
    }

    #[test]
    fn converts_assistant_history_to_completed_message_items() -> Result<(), OpenAiError> {
        let request = request_with_messages(vec![AiMessage::Assistant(AssistantMessage {
            content: vec![
                AssistantContentPart::Text {
                    text: "done".into(),
                    text_signature: None,
                },
                AssistantContentPart::ToolCall(ToolCall {
                    id: "call_1|fc_1".into(),
                    name: "read_file".into(),
                    arguments: args_map([("path", json!("README.md"))]),
                    thought_signature: None,
                }),
            ],
            api: "openai-responses".into(),
            provider: "openai".into(),
            model: "gpt-5".into(),
            response_model: None,
            response_id: None,
            diagnostics: Vec::new(),
            usage: empty_usage(),
            stop_reason: StopReason::ToolUse,
            error_message: None,
            timestamp: 2,
        })]);

        let value = to_openai_request(&request)?;

        assert_eq!(
            value["input"][0],
            json!({
                "type": "message",
                "role": "assistant",
                "content": [{ "type": "output_text", "text": "done", "annotations": [] }],
                "status": "completed"
            })
        );
        assert_eq!(
            value["input"][1],
            json!({
                "type": "function_call",
                "id": "fc_1",
                "call_id": "call_1",
                "name": "read_file",
                "arguments": "{\"path\":\"README.md\"}"
            })
        );

        Ok(())
    }

    #[test]
    fn converts_tool_result_history_to_function_call_output() -> Result<(), OpenAiError> {
        let request = request_with_messages(vec![AiMessage::ToolResult(ToolResultMessage {
            tool_call_id: "call_1|fc_1".into(),
            tool_name: "read_file".into(),
            content: vec![
                ToolResultContentPart::Text {
                    text: "line one".into(),
                    text_signature: None,
                },
                ToolResultContentPart::Text {
                    text: "line two".into(),
                    text_signature: None,
                },
            ],
            details: None,
            is_error: false,
            timestamp: 3,
        })]);

        let value = to_openai_request(&request)?;

        assert_eq!(
            value["input"][0],
            json!({
                "type": "function_call_output",
                "call_id": "call_1",
                "output": "line one\nline two"
            })
        );

        Ok(())
    }

    #[test]
    fn converts_tool_definitions_to_function_tools() -> Result<(), OpenAiError> {
        let mut request = request_with_messages(vec![AiMessage::User(UserMessage {
            content: UserContent::Text("use a tool".into()),
            timestamp: 1,
        })]);
        request.tools = vec![ToolDefinition {
            name: "read_file".into(),
            description: "Read a file".into(),
            schema: json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string" }
                },
                "required": ["path"]
            }),
        }];

        let value = to_openai_request(&request)?;

        assert_eq!(
            value["tools"],
            json!([{
                "type": "function",
                "name": "read_file",
                "description": "Read a file",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "path": { "type": "string" }
                    },
                    "required": ["path"]
                },
                "strict": false
            }])
        );

        Ok(())
    }

    #[test]
    fn maps_supported_thinking_levels_to_reasoning_effort() -> Result<(), OpenAiError> {
        for (thinking_level, effort) in [
            (ThinkingLevel::Minimal, "minimal"),
            (ThinkingLevel::Low, "low"),
            (ThinkingLevel::Medium, "medium"),
            (ThinkingLevel::High, "high"),
            (ThinkingLevel::Xhigh, "xhigh"),
        ] {
            let mut request = request_with_messages(vec![AiMessage::User(UserMessage {
                content: UserContent::Text("think".into()),
                timestamp: 1,
            })]);
            request.thinking_level = Some(thinking_level);

            let value = to_openai_request(&request)?;

            assert_eq!(value["reasoning"], json!({ "effort": effort }));
        }

        let mut off_request = request_with_messages(vec![AiMessage::User(UserMessage {
            content: UserContent::Text("do not think".into()),
            timestamp: 1,
        })]);
        off_request.thinking_level = Some(ThinkingLevel::Off);

        let value = to_openai_request(&off_request)?;

        assert!(value.get("reasoning").is_none());

        Ok(())
    }

    #[test]
    fn rejects_malformed_tool_call_ids() {
        let request = request_with_messages(vec![AiMessage::Assistant(AssistantMessage {
            content: vec![AssistantContentPart::ToolCall(ToolCall {
                id: "call_1|fc_1|extra".into(),
                name: "read_file".into(),
                arguments: Map::new(),
                thought_signature: None,
            })],
            api: "openai-responses".into(),
            provider: "openai".into(),
            model: "gpt-5".into(),
            response_model: None,
            response_id: None,
            diagnostics: Vec::new(),
            usage: empty_usage(),
            stop_reason: StopReason::ToolUse,
            error_message: None,
            timestamp: 2,
        })]);

        let error = to_openai_request(&request).unwrap_err();

        assert!(
            matches!(error, OpenAiError::InvalidRequest { message } if message.contains("call_1|fc_1|extra"))
        );
    }

    #[test]
    fn appends_responses_path_under_v1_base_url() -> Result<(), OpenAiError> {
        let base = Url::parse("https://api.openai.com/v1").unwrap();
        let with_slash = Url::parse("https://api.openai.com/v1/").unwrap();
        let nested = Url::parse("https://example.com/proxy/openai/v1/").unwrap();

        assert_eq!(
            responses_url(&base)?.as_str(),
            "https://api.openai.com/v1/responses"
        );
        assert_eq!(
            responses_url(&with_slash)?.as_str(),
            "https://api.openai.com/v1/responses"
        );
        assert_eq!(
            responses_url(&nested)?.as_str(),
            "https://example.com/proxy/openai/v1/responses"
        );

        Ok(())
    }

    fn request_with_messages(messages: Vec<AiMessage>) -> ProviderRequest {
        ProviderRequest {
            model: ModelId {
                provider: ProviderId("openai".into()),
                id: "gpt-5".into(),
            },
            system_prompt: None,
            messages,
            tools: Vec::new(),
            thinking_level: None,
        }
    }

    fn args_map(values: impl IntoIterator<Item = (&'static str, Value)>) -> Map<String, Value> {
        values
            .into_iter()
            .map(|(key, value)| (key.to_owned(), value))
            .collect()
    }

    fn empty_usage() -> Usage {
        Usage {
            input: 0,
            output: 0,
            cache_read: 0,
            cache_write: 0,
            total_tokens: 0,
            cost: UsageCost {
                input: 0.0,
                output: 0.0,
                cache_read: 0.0,
                cache_write: 0.0,
                total: 0.0,
            },
        }
    }
}
