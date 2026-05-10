use pi_agent_runtime::RuntimeEvent;
use pi_agent_types::{
    content::AssistantContentPart,
    provider::StopReason,
    tool::{ToolCall, ToolResult},
};
use serde_json::{Map, Value, json};

#[test]
fn assistant_text_event_matches_json_contract() {
    assert_event_json(
        &RuntimeEvent::AssistantText {
            text: "hello".into(),
        },
        &json!({
            "type": "assistant_text",
            "text": "hello"
        }),
    );
}

#[test]
fn assistant_thinking_event_matches_json_contract() {
    assert_event_json(
        &RuntimeEvent::AssistantThinking {
            text: "thinking".into(),
        },
        &json!({
            "type": "assistant_thinking",
            "text": "thinking"
        }),
    );
}

#[test]
fn assistant_content_event_matches_json_contract() {
    assert_event_json(
        &RuntimeEvent::AssistantContent {
            content: vec![AssistantContentPart::Text {
                text: "done".into(),
                text_signature: None,
            }],
        },
        &json!({
            "type": "assistant_content",
            "content": [
                { "type": "text", "text": "done" }
            ]
        }),
    );
}

#[test]
fn tool_call_event_matches_json_contract() {
    assert_event_json(
        &RuntimeEvent::ToolCall {
            call: ToolCall {
                id: "call-1".into(),
                name: "read".into(),
                arguments: args_map([("path", json!("README.md"))]),
                thought_signature: None,
            },
        },
        &json!({
            "type": "tool_call",
            "call": {
                "id": "call-1",
                "name": "read",
                "arguments": { "path": "README.md" }
            }
        }),
    );
}

#[test]
fn tool_result_event_matches_json_contract() {
    assert_event_json(
        &RuntimeEvent::ToolResult {
            result: ToolResult {
                call_id: "call-1".into(),
                name: "read".into(),
                success: true,
                content: "contents".into(),
            },
        },
        &json!({
            "type": "tool_result",
            "result": {
                "callId": "call-1",
                "name": "read",
                "success": true,
                "content": "contents"
            }
        }),
    );
}

#[test]
fn stop_event_matches_json_contract() {
    assert_event_json(
        &RuntimeEvent::Stop {
            reason: StopReason::Stop,
        },
        &json!({
            "type": "stop",
            "reason": "stop"
        }),
    );
}

fn assert_event_json(event: &RuntimeEvent, expected: &Value) {
    let value = serde_json::to_value(event).unwrap();
    assert_eq!(&value, expected);
    let decoded = serde_json::from_value::<RuntimeEvent>(value).unwrap();
    assert_eq!(&decoded, event);
}

fn args_map<const N: usize>(entries: [(&str, Value); N]) -> Map<String, Value> {
    entries
        .into_iter()
        .map(|(key, value)| (key.to_string(), value))
        .collect()
}
