use pi_ai_types::{
    content::{AssistantContentPart, ToolResultContentPart, UserContent},
    diagnostic::{DiagnosticRedaction, ProviderDiagnostic},
    message::{AiMessage, AssistantMessage, ToolResultMessage, UserMessage},
    model::{ModelCapabilities, ModelId, ProviderId, ThinkingLevel},
    runtime::RuntimeEvent,
    stream::{AiStreamEvent, StopReason},
    tool::{ToolCall, ToolDefinition, ToolResult},
    usage::{Usage, UsageCost},
};
use serde_json::{Map, Value, json};

#[test]
fn user_message_text_content_matches_phase_1_json() {
    let message = AiMessage::User(UserMessage {
        content: UserContent::Text("hello".into()),
        timestamp: 123,
    });

    let value = serde_json::to_value(&message).unwrap();

    assert_eq!(
        value,
        json!({
            "role": "user",
            "content": "hello",
            "timestamp": 123
        })
    );

    let decoded: AiMessage = serde_json::from_value(value).unwrap();

    assert_eq!(decoded, message);
}

#[test]
fn assistant_message_text_thinking_and_tool_call_content_matches_phase_1_json() {
    let message = AiMessage::Assistant(AssistantMessage {
        content: vec![
            AssistantContentPart::Text {
                text: "hello".into(),
                text_signature: None,
            },
            AssistantContentPart::Thinking {
                thinking: "reasoning".into(),
                thinking_signature: Some("sig".into()),
                redacted: Some(false),
            },
            AssistantContentPart::ToolCall(ToolCall {
                id: "call-1".into(),
                name: "read".into(),
                arguments: args_map([("path", json!("README.md"))]),
                thought_signature: Some("thought-signature".into()),
            }),
        ],
        api: "openai-responses".into(),
        provider: "openai".into(),
        model: "gpt-5".into(),
        response_model: Some("gpt-5-2026-01-01".into()),
        response_id: Some("resp-1".into()),
        diagnostics: vec![diagnostic()],
        usage: usage(),
        stop_reason: StopReason::ToolUse,
        error_message: None,
        timestamp: 456,
    });

    let value = serde_json::to_value(&message).unwrap();

    assert_eq!(
        value,
        json!({
            "role": "assistant",
            "content": [
                { "type": "text", "text": "hello" },
                {
                    "type": "thinking",
                    "thinking": "reasoning",
                    "thinkingSignature": "sig",
                    "redacted": false
                },
                {
                    "type": "toolCall",
                    "id": "call-1",
                    "name": "read",
                    "arguments": { "path": "README.md" },
                    "thoughtSignature": "thought-signature"
                }
            ],
            "api": "openai-responses",
            "provider": "openai",
            "model": "gpt-5",
            "responseModel": "gpt-5-2026-01-01",
            "responseId": "resp-1",
            "diagnostics": [diagnostic_json()],
            "usage": usage_json(),
            "stopReason": "toolUse",
            "timestamp": 456
        })
    );

    let decoded: AiMessage = serde_json::from_value(value).unwrap();

    assert_eq!(decoded, message);
}

#[test]
fn tool_result_message_matches_phase_1_json() {
    let message = AiMessage::ToolResult(ToolResultMessage {
        tool_call_id: "call-1".into(),
        tool_name: "read".into(),
        content: vec![ToolResultContentPart::Text {
            text: "file contents".into(),
            text_signature: None,
        }],
        details: Some(json!({ "bytes": 13 })),
        is_error: false,
        timestamp: 789,
    });

    let value = serde_json::to_value(&message).unwrap();

    assert_eq!(
        value,
        json!({
            "role": "toolResult",
            "toolCallId": "call-1",
            "toolName": "read",
            "content": [{ "type": "text", "text": "file contents" }],
            "details": { "bytes": 13 },
            "isError": false,
            "timestamp": 789
        })
    );

    let decoded: AiMessage = serde_json::from_value(value).unwrap();

    assert_eq!(decoded, message);
}

#[test]
fn model_id_and_capabilities_are_serializable_data() {
    let model = ModelId {
        provider: ProviderId("openai".into()),
        id: "gpt-5".into(),
    };
    let capabilities = ModelCapabilities {
        tools: true,
        vision: true,
        thinking: Some(ThinkingLevel::High),
        json_output: true,
    };

    assert_eq!(
        serde_json::to_value(&model).unwrap(),
        json!({
            "provider": "openai",
            "id": "gpt-5"
        })
    );
    assert_eq!(
        serde_json::to_value(capabilities).unwrap(),
        json!({
            "tools": true,
            "vision": true,
            "thinking": "high",
            "json_output": true
        })
    );
}

#[test]
fn tool_definition_call_and_result_are_serializable_data() {
    let definition = ToolDefinition {
        name: "read".into(),
        description: "Read a file".into(),
        schema: json!({
            "type": "object",
            "properties": {
                "path": { "type": "string" }
            }
        }),
    };
    let call = ToolCall {
        id: "call-1".into(),
        name: "read".into(),
        arguments: args_map([("path", json!("README.md"))]),
        thought_signature: None,
    };
    let result = ToolResult {
        call_id: "call-1".into(),
        name: "read".into(),
        success: true,
        content: "contents".into(),
    };

    assert_eq!(
        serde_json::to_value(&definition).unwrap(),
        json!({
            "name": "read",
            "description": "Read a file",
            "schema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string" }
                }
            }
        })
    );
    assert_eq!(
        serde_json::to_value(&call).unwrap(),
        json!({
            "id": "call-1",
            "name": "read",
            "arguments": { "path": "README.md" }
        })
    );
    assert_eq!(
        serde_json::to_value(&result).unwrap(),
        json!({
            "callId": "call-1",
            "name": "read",
            "success": true,
            "content": "contents"
        })
    );
}

#[test]
fn usage_is_serializable_data() {
    assert_eq!(serde_json::to_value(usage()).unwrap(), usage_json());
}

#[test]
fn stop_reasons_keep_phase_1_values() {
    assert_eq!(
        serde_json::to_value(StopReason::Stop).unwrap(),
        json!("stop")
    );
    assert_eq!(
        serde_json::to_value(StopReason::Length).unwrap(),
        json!("length")
    );
    assert_eq!(
        serde_json::to_value(StopReason::ToolUse).unwrap(),
        json!("toolUse")
    );
    assert_eq!(
        serde_json::to_value(StopReason::Error).unwrap(),
        json!("error")
    );
    assert_eq!(
        serde_json::to_value(StopReason::Aborted).unwrap(),
        json!("aborted")
    );
}

#[test]
fn stream_events_match_phase_1_tagged_json() {
    let events = [
        (
            AiStreamEvent::TextDelta {
                text: "hello".into(),
            },
            json!({ "type": "text_delta", "text": "hello" }),
        ),
        (
            AiStreamEvent::ThinkingDelta {
                text: "thinking".into(),
            },
            json!({ "type": "thinking_delta", "text": "thinking" }),
        ),
        (
            AiStreamEvent::Content {
                content: vec![AssistantContentPart::Text {
                    text: "hello".into(),
                    text_signature: None,
                }],
            },
            json!({
                "type": "content",
                "content": [{ "type": "text", "text": "hello" }]
            }),
        ),
        (
            AiStreamEvent::ToolCall(ToolCall {
                id: "call-1".into(),
                name: "read".into(),
                arguments: args_map([("path", json!("README.md"))]),
                thought_signature: Some("thought-signature".into()),
            }),
            json!({
                "type": "tool_call",
                "id": "call-1",
                "name": "read",
                "arguments": { "path": "README.md" },
                "thoughtSignature": "thought-signature"
            }),
        ),
        (
            AiStreamEvent::Usage { usage: usage() },
            json!({ "type": "usage", "usage": usage_json() }),
        ),
        (
            AiStreamEvent::Stop {
                reason: StopReason::Stop,
            },
            json!({ "type": "stop", "stopReason": "stop" }),
        ),
    ];

    for (event, expected) in events {
        let value = serde_json::to_value(&event).unwrap();
        assert_eq!(value, expected);

        let decoded: AiStreamEvent = serde_json::from_value(value).unwrap();
        assert_eq!(decoded, event);
    }
}

#[test]
fn runtime_events_match_json_contract() {
    let event = RuntimeEvent::ToolResult {
        result: ToolResult {
            call_id: "call-1".into(),
            name: "read".into(),
            success: true,
            content: "contents".into(),
        },
    };
    let value = serde_json::to_value(&event).unwrap();

    assert_eq!(
        value,
        json!({
            "type": "tool_result",
            "result": {
                "callId": "call-1",
                "name": "read",
                "success": true,
                "content": "contents"
            }
        })
    );

    let decoded: RuntimeEvent = serde_json::from_value(value).unwrap();

    assert_eq!(decoded, event);
}

#[test]
fn provider_diagnostic_redaction_fields_are_serializable_data() {
    let diagnostic = diagnostic();

    let value = serde_json::to_value(&diagnostic).unwrap();

    assert_eq!(value, diagnostic_json());

    let decoded: ProviderDiagnostic = serde_json::from_value(value).unwrap();

    assert_eq!(decoded, diagnostic);
}

fn usage() -> Usage {
    Usage {
        input: 10,
        output: 20,
        cache_read: 3,
        cache_write: 4,
        total_tokens: 37,
        cost: UsageCost {
            input: 0.1,
            output: 0.2,
            cache_read: 0.03,
            cache_write: 0.04,
            total: 0.37,
        },
    }
}

fn usage_json() -> Value {
    json!({
        "input": 10,
        "output": 20,
        "cacheRead": 3,
        "cacheWrite": 4,
        "totalTokens": 37,
        "cost": {
            "input": 0.1,
            "output": 0.2,
            "cacheRead": 0.03,
            "cacheWrite": 0.04,
            "total": 0.37
        }
    })
}

fn diagnostic() -> ProviderDiagnostic {
    ProviderDiagnostic {
        kind: "request".into(),
        message: "request body redacted".into(),
        redaction: Some(DiagnosticRedaction {
            fields: vec!["headers.authorization".into(), "body.messages".into()],
            reason: Some("contains credentials and prompt text".into()),
        }),
        metadata: args_map([("status", json!(200))]),
    }
}

fn diagnostic_json() -> Value {
    json!({
        "kind": "request",
        "message": "request body redacted",
        "redaction": {
            "fields": ["headers.authorization", "body.messages"],
            "reason": "contains credentials and prompt text"
        },
        "metadata": {
            "status": 200
        }
    })
}

fn args_map(entries: impl IntoIterator<Item = (&'static str, Value)>) -> Map<String, Value> {
    entries
        .into_iter()
        .map(|(key, value)| (key.to_owned(), value))
        .collect()
}
