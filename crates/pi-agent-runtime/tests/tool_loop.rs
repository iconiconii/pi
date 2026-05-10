use pi_agent_runtime::{AgentRuntime, RuntimeEvent};
use pi_agent_types::{
    content::ToolResultContentPart,
    message::AgentMessage,
    model::{ModelId, ProviderId},
    provider::StopReason,
    session::SessionHeader,
    tool::ToolCall,
};
use pi_provider_fake::{FakeProvider, FakeStep};
use pi_session::SessionStore;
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
        AgentMessage::ToolResult(result)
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
            .any(|message| matches!(message, AgentMessage::ToolResult(_)))
    );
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
