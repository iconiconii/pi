use pi_agent_runtime::{AgentRuntime, RuntimeError, RuntimeEvent};
use pi_ai_test_support::{FakeProvider, FakeStep};
use pi_ai_types::{
    content::{AssistantContentPart, ToolResultContentPart},
    message::AiMessage,
    model::{ModelId, ProviderId},
    stream::StopReason,
    tool::ToolCall,
};
use pi_session::{SessionHeader, SessionStore};
use pi_tools::ReadTool;
use serde_json::json;

#[tokio::test]
async fn tool_call_executes_and_continues_to_final_text() {
    let temp_dir = tempfile::tempdir().expect("temp dir should be created");
    std::fs::write(temp_dir.path().join("note.txt"), "file contents")
        .expect("fixture file should be written");
    let path = temp_dir.path().join("session.jsonl");
    let session = SessionStore::create(&path, session_header(temp_dir.path().to_string_lossy()))
        .expect("session should be created");
    let tool_call = ToolCall {
        id: "call-1".into(),
        name: "read".into(),
        arguments: [("path".to_owned(), json!("note.txt"))]
            .into_iter()
            .collect(),
        thought_signature: None,
    };
    let provider = FakeProvider::sequence(vec![
        vec![
            FakeStep::ToolCall(tool_call.clone()),
            FakeStep::Stop(StopReason::ToolUse),
        ],
        vec![
            FakeStep::Text("done".into()),
            FakeStep::Stop(StopReason::Stop),
        ],
    ]);
    let mut runtime = AgentRuntime::new(
        provider.clone(),
        session,
        fake_model(),
        vec![Box::new(ReadTool)],
    );

    let events = runtime
        .prompt("read it")
        .await
        .expect("prompt should succeed");

    assert!(events.contains(&RuntimeEvent::ToolCall { call: tool_call }));
    assert!(events.iter().any(|event| matches!(
        event,
        RuntimeEvent::ToolResult { result }
            if result.call_id == "call-1"
                && result.name == "read"
                && result.success
                && result.content == "file contents"
    )));
    assert!(events.contains(&RuntimeEvent::AssistantText {
        text: "done".into()
    }));

    let messages = runtime
        .session()
        .active_messages()
        .expect("active messages should load");
    assert_eq!(messages.len(), 4);
    assert!(matches!(
        &messages[2],
        AiMessage::ToolResult(result)
            if result.tool_call_id == "call-1"
                && result.tool_name == "read"
                && !result.is_error
                && result.content == vec![ToolResultContentPart::Text {
                    text: "file contents".into(),
                    text_signature: None
                }]
    ));

    let requests = provider.requests();
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[0].messages.len(), 1);
    assert_eq!(requests[0].tools.len(), 1);
    assert_eq!(requests[0].tools[0].name, "read");
    assert_eq!(requests[0].tools[0].schema["required"], json!(["path"]));
    assert!(
        requests[1]
            .messages
            .iter()
            .any(|message| matches!(message, AiMessage::ToolResult(_)))
    );
}

#[tokio::test]
async fn prompt_with_event_sink_observes_tool_result_before_final_text() {
    let temp_dir = tempfile::tempdir().expect("temp dir should be created");
    std::fs::write(temp_dir.path().join("note.txt"), "file contents")
        .expect("fixture file should be written");
    let path = temp_dir.path().join("session.jsonl");
    let session = SessionStore::create(&path, session_header(temp_dir.path().to_string_lossy()))
        .expect("session should be created");
    let tool_call = ToolCall {
        id: "call-1".into(),
        name: "read".into(),
        arguments: [("path".to_owned(), json!("note.txt"))]
            .into_iter()
            .collect(),
        thought_signature: None,
    };
    let provider = FakeProvider::sequence(vec![
        vec![
            FakeStep::ToolCall(tool_call),
            FakeStep::Stop(StopReason::ToolUse),
        ],
        vec![
            FakeStep::Text("done".into()),
            FakeStep::Stop(StopReason::Stop),
        ],
    ]);
    let mut runtime = AgentRuntime::new(provider, session, fake_model(), vec![Box::new(ReadTool)]);
    let mut seen = Vec::new();

    let events = runtime
        .prompt_with_event_sink("read it", |event| {
            seen.push(event.clone());
            Ok(())
        })
        .await
        .expect("prompt should succeed");

    assert_eq!(seen, events);
    let tool_result_position = seen
        .iter()
        .position(|event| matches!(event, RuntimeEvent::ToolResult { .. }))
        .expect("tool result should be observed");
    let final_text_position = seen
        .iter()
        .position(|event| {
            matches!(
                event,
                RuntimeEvent::AssistantText { text } if text == "done"
            )
        })
        .expect("final text should be observed");
    assert!(tool_result_position < final_text_position);
}

#[tokio::test]
async fn tool_result_sink_failure_does_not_persist_or_continue() {
    let temp_dir = tempfile::tempdir().expect("temp dir should be created");
    std::fs::write(temp_dir.path().join("note.txt"), "file contents")
        .expect("fixture file should be written");
    let path = temp_dir.path().join("session.jsonl");
    let session = SessionStore::create(&path, session_header(temp_dir.path().to_string_lossy()))
        .expect("session should be created");
    let provider = FakeProvider::sequence(vec![
        vec![
            FakeStep::ToolCall(read_call("call-1")),
            FakeStep::Stop(StopReason::ToolUse),
        ],
        vec![
            FakeStep::Text("done".into()),
            FakeStep::Stop(StopReason::Stop),
        ],
    ]);
    let mut runtime = AgentRuntime::new(
        provider.clone(),
        session,
        fake_model(),
        vec![Box::new(ReadTool)],
    );

    let error = runtime
        .prompt_with_event_sink("read it", |event| {
            if matches!(event, RuntimeEvent::ToolResult { .. }) {
                return Err(RuntimeError::EventSink {
                    message: "writer closed".into(),
                });
            }
            Ok(())
        })
        .await
        .expect_err("tool result sink failure should stop the prompt");

    assert!(matches!(
        error,
        RuntimeError::EventSink { message } if message == "writer closed"
    ));
    let messages = runtime
        .session()
        .active_messages()
        .expect("active messages should load");
    assert_eq!(messages.len(), 2);
    assert!(
        messages
            .iter()
            .all(|message| !matches!(message, AiMessage::ToolResult(_)))
    );
    assert_eq!(provider.requests().len(), 1);
}

#[tokio::test]
async fn duplicate_tool_call_ids_are_observed_but_executed_once() {
    let temp_dir = tempfile::tempdir().expect("temp dir should be created");
    std::fs::write(temp_dir.path().join("note.txt"), "file contents")
        .expect("fixture file should be written");
    let path = temp_dir.path().join("session.jsonl");
    let session = SessionStore::create(&path, session_header(temp_dir.path().to_string_lossy()))
        .expect("session should be created");
    let tool_call = read_call("call-1");
    let provider = FakeProvider::sequence(vec![
        vec![
            FakeStep::Content(vec![AssistantContentPart::ToolCall(tool_call.clone())]),
            FakeStep::ToolCall(tool_call),
            FakeStep::Stop(StopReason::ToolUse),
        ],
        vec![
            FakeStep::Text("done".into()),
            FakeStep::Stop(StopReason::Stop),
        ],
    ]);
    let mut runtime = AgentRuntime::new(
        provider.clone(),
        session,
        fake_model(),
        vec![Box::new(ReadTool)],
    );

    let events = runtime
        .prompt("read it")
        .await
        .expect("prompt should succeed");

    assert_eq!(
        events
            .iter()
            .filter(|event| matches!(event, RuntimeEvent::ToolCall { call } if call.id == "call-1"))
            .count(),
        2
    );
    assert_eq!(
        events
            .iter()
            .filter(|event| matches!(event, RuntimeEvent::ToolResult { result } if result.call_id == "call-1"))
            .count(),
        1
    );

    let messages = runtime
        .session()
        .active_messages()
        .expect("active messages should load");
    assert_eq!(
        messages
            .iter()
            .filter(|message| matches!(message, AiMessage::ToolResult(result) if result.tool_call_id == "call-1"))
            .count(),
        1
    );
    let persisted_assistant_tool_calls = assistant_tool_call_count(&messages, "call-1");
    assert_eq!(persisted_assistant_tool_calls, 1);

    let requests = provider.requests();
    assert_eq!(requests.len(), 2);
    assert_eq!(
        assistant_tool_call_count(&requests[1].messages, "call-1"),
        1
    );
    assert_eq!(tool_result_count(&requests[1].messages, "call-1"), 1);
}

fn read_call(id: &str) -> ToolCall {
    ToolCall {
        id: id.into(),
        name: "read".into(),
        arguments: [("path".to_owned(), json!("note.txt"))]
            .into_iter()
            .collect(),
        thought_signature: None,
    }
}

fn assistant_tool_call_count(messages: &[AiMessage], id: &str) -> usize {
    messages
        .iter()
        .filter_map(|message| match message {
            AiMessage::Assistant(assistant) => Some(&assistant.content),
            _ => None,
        })
        .flatten()
        .filter(|part| matches!(part, AssistantContentPart::ToolCall(call) if call.id == id))
        .count()
}

fn tool_result_count(messages: &[AiMessage], id: &str) -> usize {
    messages
        .iter()
        .filter(
            |message| matches!(message, AiMessage::ToolResult(result) if result.tool_call_id == id),
        )
        .count()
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
        id: "session-runtime-tools".into(),
        timestamp: "2026-05-10T00:00:00.000Z".into(),
        cwd: cwd.into(),
        parent_session: None,
    }
}
