use pi_agent_types::{
    content::{AssistantContentPart, ToolResultContentPart, UserContent, UserContentPart},
    message::{AgentMessage, AssistantMessage, ToolResultMessage, Usage, UsageCost, UserMessage},
    model::{ModelId, ProviderId, ThinkingLevel},
    provider::{ProviderEvent, StopReason},
    session::{
        MessageEntry, ModelChangeEntry, SessionEntry, SessionHeader, SessionInfoEntry,
        ThinkingLevelChangeEntry,
    },
    tool::{ToolCall, ToolResult},
};
use serde_json::{Map, Value, json};

#[test]
fn user_message_matches_ts_json() {
    let message = AgentMessage::User(UserMessage {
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
    assert!(value.get("id").is_none());

    let decoded: AgentMessage = serde_json::from_value(value).unwrap();

    assert_eq!(decoded, message);
}

#[test]
fn assistant_message_matches_ts_json_with_tool_call_content() {
    let message = AgentMessage::Assistant(AssistantMessage {
        content: vec![
            AssistantContentPart::Text {
                text: "hello".into(),
                text_signature: None,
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
        diagnostics: vec![json!({ "kind": "note" })],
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
            "diagnostics": [{ "kind": "note" }],
            "usage": usage_json(),
            "stopReason": "toolUse",
            "timestamp": 456
        })
    );

    let decoded: AgentMessage = serde_json::from_value(value).unwrap();

    assert_eq!(decoded, message);
}

#[test]
fn tool_result_message_matches_ts_json() {
    let message = AgentMessage::ToolResult(ToolResultMessage {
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
    assert!(value.get("result").is_none());

    let decoded: AgentMessage = serde_json::from_value(value).unwrap();

    assert_eq!(decoded, message);
}

#[test]
fn provider_text_delta_matches_ts_json() {
    let event = ProviderEvent::TextDelta {
        text: "hello".into(),
    };

    let value = serde_json::to_value(&event).unwrap();

    assert_eq!(
        value,
        json!({
            "type": "text_delta",
            "text": "hello"
        })
    );

    let decoded: ProviderEvent = serde_json::from_value(value).unwrap();

    assert_eq!(decoded, event);
}

#[test]
fn provider_thinking_delta_matches_ts_json() {
    let event = ProviderEvent::ThinkingDelta {
        text: "thinking".into(),
    };

    let value = serde_json::to_value(&event).unwrap();

    assert_eq!(
        value,
        json!({
            "type": "thinking_delta",
            "text": "thinking"
        })
    );

    let decoded: ProviderEvent = serde_json::from_value(value).unwrap();

    assert_eq!(decoded, event);
}

#[test]
fn provider_tool_call_matches_ts_json() {
    let event = ProviderEvent::ToolCall(ToolCall {
        id: "call-1".into(),
        name: "read".into(),
        arguments: args_map([("path", json!("README.md"))]),
        thought_signature: Some("thought-signature".into()),
    });

    let value = serde_json::to_value(&event).unwrap();

    assert_eq!(
        value,
        json!({
            "type": "tool_call",
            "id": "call-1",
            "name": "read",
            "arguments": { "path": "README.md" },
            "thoughtSignature": "thought-signature"
        })
    );

    let decoded: ProviderEvent = serde_json::from_value(value).unwrap();

    assert_eq!(decoded, event);
}

#[test]
fn provider_content_matches_ts_json() {
    let event = ProviderEvent::Content {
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
        ],
    };

    let value = serde_json::to_value(&event).unwrap();

    assert_eq!(
        value,
        json!({
            "type": "content",
            "content": [
                { "type": "text", "text": "hello" },
                {
                    "type": "thinking",
                    "thinking": "reasoning",
                    "thinkingSignature": "sig",
                    "redacted": false
                }
            ]
        })
    );

    let decoded: ProviderEvent = serde_json::from_value(value).unwrap();

    assert_eq!(decoded, event);
}

#[test]
fn provider_stop_matches_ts_json() {
    let event = ProviderEvent::Stop {
        reason: StopReason::Stop,
    };

    let value = serde_json::to_value(&event).unwrap();

    assert_eq!(
        value,
        json!({
            "type": "stop",
            "stopReason": "stop"
        })
    );

    let decoded: ProviderEvent = serde_json::from_value(value).unwrap();

    assert_eq!(decoded, event);
}

#[test]
fn session_header_matches_ts_json() {
    let entry = SessionEntry::Session(SessionHeader {
        id: "session-1".into(),
        timestamp: "2026-05-10T00:00:00.000Z".into(),
        cwd: "/tmp/project".into(),
        version: Some(2),
        parent_session: Some("parent.jsonl".into()),
    });

    let value = serde_json::to_value(&entry).unwrap();

    assert_eq!(
        value,
        json!({
            "type": "session",
            "id": "session-1",
            "timestamp": "2026-05-10T00:00:00.000Z",
            "cwd": "/tmp/project",
            "version": 2,
            "parentSession": "parent.jsonl"
        })
    );

    let decoded: SessionEntry = serde_json::from_value(value).unwrap();

    assert_eq!(decoded, entry);
}

#[test]
fn message_entry_matches_ts_json() {
    let entry = SessionEntry::Message(MessageEntry {
        id: "entry-1".into(),
        parent_id: None,
        timestamp: "2026-05-10T00:00:01.000Z".into(),
        message: AgentMessage::User(UserMessage {
            content: UserContent::Parts(vec![UserContentPart::Image {
                data: "base64".into(),
                mime_type: "image/png".into(),
            }]),
            timestamp: 123,
        }),
    });

    let value = serde_json::to_value(&entry).unwrap();

    assert_eq!(
        value,
        json!({
            "type": "message",
            "id": "entry-1",
            "parentId": null,
            "timestamp": "2026-05-10T00:00:01.000Z",
            "message": {
                "role": "user",
                "content": [{ "type": "image", "data": "base64", "mimeType": "image/png" }],
                "timestamp": 123
            }
        })
    );
}

#[test]
fn model_change_matches_ts_json() {
    let entry = SessionEntry::ModelChange(ModelChangeEntry {
        id: "entry-2".into(),
        parent_id: Some("entry-1".into()),
        timestamp: "2026-05-10T00:00:02.000Z".into(),
        provider: "openai".into(),
        model_id: "gpt-5".into(),
    });

    let value = serde_json::to_value(&entry).unwrap();

    assert_eq!(
        value,
        json!({
            "type": "model_change",
            "id": "entry-2",
            "parentId": "entry-1",
            "timestamp": "2026-05-10T00:00:02.000Z",
            "provider": "openai",
            "modelId": "gpt-5"
        })
    );
    assert!(value.get("model").is_none());
}

#[test]
fn thinking_level_change_matches_ts_json() {
    let entry = SessionEntry::ThinkingLevelChange(ThinkingLevelChangeEntry {
        id: "entry-3".into(),
        parent_id: Some("entry-2".into()),
        timestamp: "2026-05-10T00:00:03.000Z".into(),
        thinking_level: "minimal".into(),
    });

    assert_eq!(
        serde_json::to_value(&entry).unwrap(),
        json!({
            "type": "thinking_level_change",
            "id": "entry-3",
            "parentId": "entry-2",
            "timestamp": "2026-05-10T00:00:03.000Z",
            "thinkingLevel": "minimal"
        })
    );
}

#[test]
fn session_info_matches_ts_json() {
    let entry = SessionEntry::SessionInfo(SessionInfoEntry {
        id: "entry-4".into(),
        parent_id: None,
        timestamp: "2026-05-10T00:00:04.000Z".into(),
        name: Some("Feature work".into()),
    });

    assert_eq!(
        serde_json::to_value(&entry).unwrap(),
        json!({
            "type": "session_info",
            "id": "entry-4",
            "parentId": null,
            "timestamp": "2026-05-10T00:00:04.000Z",
            "name": "Feature work"
        })
    );
}

#[test]
fn model_and_tool_result_are_plain_data() {
    let model = ModelId {
        provider: ProviderId("fake".into()),
        id: "fake-model".into(),
    };
    let result = ToolResult {
        call_id: "call-1".into(),
        name: "read".into(),
        success: true,
        content: "file contents".into(),
    };

    assert_eq!(model.provider.0, "fake");
    assert_eq!(ThinkingLevel::Medium.as_str(), "medium");
    assert!(result.success);
}

#[test]
fn thinking_level_as_str_uses_coding_agent_values() {
    assert_eq!(ThinkingLevel::Off.as_str(), "off");
    assert_eq!(ThinkingLevel::Minimal.as_str(), "minimal");
    assert_eq!(ThinkingLevel::Low.as_str(), "low");
    assert_eq!(ThinkingLevel::Medium.as_str(), "medium");
    assert_eq!(ThinkingLevel::High.as_str(), "high");
    assert_eq!(ThinkingLevel::Xhigh.as_str(), "xhigh");
}

#[test]
fn thinking_level_serde_uses_coding_agent_values() {
    let cases = [
        (ThinkingLevel::Off, "\"off\""),
        (ThinkingLevel::Minimal, "\"minimal\""),
        (ThinkingLevel::Low, "\"low\""),
        (ThinkingLevel::Medium, "\"medium\""),
        (ThinkingLevel::High, "\"high\""),
        (ThinkingLevel::Xhigh, "\"xhigh\""),
    ];

    for (level, json) in cases {
        assert_eq!(serde_json::to_string(&level).unwrap(), json);
        assert_eq!(serde_json::from_str::<ThinkingLevel>(json).unwrap(), level);
    }
}

#[test]
fn stop_reason_serde_uses_ts_compatible_json() {
    let cases = [
        (StopReason::Stop, "\"stop\""),
        (StopReason::Length, "\"length\""),
        (StopReason::ToolUse, "\"toolUse\""),
        (StopReason::Error, "\"error\""),
        (StopReason::Aborted, "\"aborted\""),
    ];

    for (reason, json) in cases {
        assert_eq!(serde_json::to_string(&reason).unwrap(), json);
        assert_eq!(serde_json::from_str::<StopReason>(json).unwrap(), reason);
    }
}

#[test]
fn assistant_message_deserializes_stop_reason_stop() {
    let json = r#"{
        "role": "assistant",
        "content": [],
        "api": "openai-responses",
        "provider": "openai",
        "model": "gpt-5",
        "usage": {
            "input": 1,
            "output": 2,
            "cacheRead": 3,
            "cacheWrite": 4,
            "totalTokens": 10,
            "cost": {
                "input": 0.1,
                "output": 0.2,
                "cacheRead": 0.3,
                "cacheWrite": 0.4,
                "total": 1.0
            }
        },
        "stopReason": "stop",
        "timestamp": 456
    }"#;

    let decoded: AgentMessage = serde_json::from_str(json).unwrap();

    assert_eq!(
        decoded,
        AgentMessage::Assistant(AssistantMessage {
            content: Vec::new(),
            api: "openai-responses".into(),
            provider: "openai".into(),
            model: "gpt-5".into(),
            response_model: None,
            response_id: None,
            diagnostics: Vec::new(),
            usage: usage(),
            stop_reason: StopReason::Stop,
            error_message: None,
            timestamp: 456,
        })
    );
}

fn usage() -> Usage {
    Usage {
        input: 1,
        output: 2,
        cache_read: 3,
        cache_write: 4,
        total_tokens: 10,
        cost: UsageCost {
            input: 0.1,
            output: 0.2,
            cache_read: 0.3,
            cache_write: 0.4,
            total: 1.0,
        },
    }
}

fn usage_json() -> Value {
    json!({
        "input": 1,
        "output": 2,
        "cacheRead": 3,
        "cacheWrite": 4,
        "totalTokens": 10,
        "cost": {
            "input": 0.1,
            "output": 0.2,
            "cacheRead": 0.3,
            "cacheWrite": 0.4,
            "total": 1.0
        }
    })
}

fn args_map(values: impl IntoIterator<Item = (&'static str, Value)>) -> Map<String, Value> {
    values
        .into_iter()
        .map(|(key, value)| (key.to_string(), value))
        .collect()
}
