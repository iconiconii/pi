use pi_agent_runtime::{AgentRuntime, RuntimeEvent};
use pi_agent_types::{
    content::{AssistantContentPart, UserContent},
    message::AgentMessage,
    model::{ModelId, ProviderId},
    provider::StopReason,
    session::{SessionEntry, SessionHeader},
};
use pi_provider_fake::{FakeProvider, FakeStep};
use pi_session::SessionStore;

#[tokio::test]
async fn prompt_persists_user_and_final_assistant_message() {
    let temp_dir = tempfile::tempdir().expect("temp dir should be created");
    let path = temp_dir.path().join("session.jsonl");
    let session = SessionStore::create(&path, session_header(temp_dir.path().to_string_lossy()))
        .expect("session should be created");
    let provider = FakeProvider::new(vec![
        FakeStep::Text("hello".into()),
        FakeStep::Stop(StopReason::Stop),
    ]);
    let mut runtime = AgentRuntime::new(provider.clone(), session, fake_model(), Vec::new());

    let events = runtime.prompt("hi").await.expect("prompt should succeed");

    assert_eq!(
        events,
        vec![
            RuntimeEvent::AssistantText {
                text: "hello".into()
            },
            RuntimeEvent::Stop {
                reason: StopReason::Stop
            }
        ]
    );

    let entries = runtime.session().entries();
    assert_eq!(entries.len(), 3);
    assert!(matches!(
        &entries[1],
        SessionEntry::Message(entry)
            if matches!(
                &entry.message,
                AgentMessage::User(user)
                    if user.content == UserContent::Text("hi".into())
            )
    ));
    assert!(matches!(
        &entries[2],
        SessionEntry::Message(entry)
            if matches!(
                &entry.message,
                AgentMessage::Assistant(assistant)
                    if assistant.content == vec![AssistantContentPart::Text {
                        text: "hello".into(),
                        text_signature: None
                    }]
                    && assistant.stop_reason == StopReason::Stop
            )
    ));

    let requests = provider.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].messages.len(), 1);
}

#[tokio::test]
async fn assistant_message_uses_configured_api_metadata() {
    let temp_dir = tempfile::tempdir().expect("temp dir should be created");
    let path = temp_dir.path().join("session.jsonl");
    let session = SessionStore::create(&path, session_header(temp_dir.path().to_string_lossy()))
        .expect("session should be created");
    let provider = FakeProvider::new(vec![
        FakeStep::Text("hello".into()),
        FakeStep::Stop(StopReason::Stop),
    ]);
    let mut runtime =
        AgentRuntime::with_api(provider, session, fake_model(), Vec::new(), "fake-api");

    runtime.prompt("hi").await.expect("prompt should succeed");

    assert!(matches!(
        &runtime.session().entries()[2],
        SessionEntry::Message(entry)
            if matches!(
                &entry.message,
                AgentMessage::Assistant(assistant) if assistant.api == "fake-api"
            )
    ));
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
        id: "session-runtime-text".into(),
        timestamp: "2026-05-10T00:00:00.000Z".into(),
        cwd: cwd.into(),
        parent_session: None,
    }
}
