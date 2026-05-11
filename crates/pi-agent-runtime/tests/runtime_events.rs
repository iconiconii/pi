use pi_agent_runtime::{AgentRuntime, RuntimeError, RuntimeEvent};
use pi_ai_provider::ProviderClient;
use pi_ai_test_support::{FakeProvider, FakeStep};
use pi_ai_types::{
    content::AssistantContentPart,
    model::{ModelId, ProviderId},
    stream::StopReason,
    tool::{ToolCall, ToolResult},
};
use pi_session::{SessionHeader, SessionStore};
use serde_json::{Map, Value, json};
use tempfile::TempDir;

#[tokio::test]
async fn prompt_with_event_sink_observes_events_in_order() {
    let mut seen = Vec::new();
    let (mut runtime, _temp_dir) = runtime_with_fake_provider(FakeProvider::new(vec![
        FakeStep::Text("a".into()),
        FakeStep::Text("b".into()),
        FakeStep::Stop(StopReason::Stop),
    ]));

    let events = runtime
        .prompt_with_event_sink("hello", |event| {
            seen.push(event.clone());
            Ok(())
        })
        .await
        .expect("prompt should succeed");

    assert_eq!(seen, events);
    assert_eq!(
        events,
        vec![
            RuntimeEvent::AssistantText { text: "a".into() },
            RuntimeEvent::AssistantText { text: "b".into() },
            RuntimeEvent::Stop {
                reason: StopReason::Stop
            }
        ]
    );
}

#[tokio::test]
async fn boxed_provider_client_can_drive_runtime() {
    let provider: Box<dyn ProviderClient> = Box::new(FakeProvider::new(vec![
        FakeStep::Text("boxed".into()),
        FakeStep::Stop(StopReason::Stop),
    ]));
    let (mut runtime, _temp_dir) = runtime_with_fake_provider(provider);

    let events = runtime
        .prompt("hello")
        .await
        .expect("prompt should succeed");

    assert_eq!(
        events,
        vec![
            RuntimeEvent::AssistantText {
                text: "boxed".into()
            },
            RuntimeEvent::Stop {
                reason: StopReason::Stop
            }
        ]
    );
}

#[tokio::test]
async fn configured_system_prompt_reaches_provider_requests() {
    let provider = FakeProvider::new(vec![
        FakeStep::Text("ok".into()),
        FakeStep::Stop(StopReason::Stop),
    ]);
    let (mut runtime, _temp_dir) = runtime_with_fake_provider(provider.clone());
    runtime.set_system_prompt(Some("Project context.".into()));

    runtime
        .prompt("hello")
        .await
        .expect("prompt should succeed");

    let requests = provider.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(
        requests[0].system_prompt.as_deref(),
        Some("Project context.")
    );
}

#[tokio::test]
async fn sink_failure_returns_event_sink_error() {
    let (mut runtime, _temp_dir) = runtime_with_fake_provider(FakeProvider::new(vec![
        FakeStep::Text("a".into()),
        FakeStep::Stop(StopReason::Stop),
    ]));

    let error = runtime
        .prompt_with_event_sink("hello", |_| {
            Err(RuntimeError::EventSink {
                message: "writer closed".into(),
            })
        })
        .await
        .expect_err("sink error should stop the prompt");

    assert!(matches!(
        error,
        RuntimeError::EventSink { message } if message == "writer closed"
    ));
}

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

fn runtime_with_fake_provider<P>(provider: P) -> (AgentRuntime<P>, TempDir)
where
    P: ProviderClient,
{
    let temp_dir = tempfile::tempdir().expect("temp dir should be created");
    let path = temp_dir.path().join("session.jsonl");
    let session = SessionStore::create(&path, session_header(temp_dir.path().to_string_lossy()))
        .expect("session should be created");

    (
        AgentRuntime::new(provider, session, fake_model(), Vec::new()),
        temp_dir,
    )
}

fn fake_model() -> ModelId {
    ModelId {
        provider: ProviderId("fake".into()),
        id: "fake-model".into(),
    }
}

fn session_header(cwd: impl Into<String>) -> SessionHeader {
    SessionHeader {
        version: Some(2),
        id: "session-runtime-events".into(),
        timestamp: "2026-05-10T00:00:00.000Z".into(),
        cwd: cwd.into(),
        parent_session: None,
    }
}
