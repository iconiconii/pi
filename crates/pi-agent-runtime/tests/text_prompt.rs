use pi_agent_runtime::{AgentRuntime, RuntimeEvent};
use pi_ai_test_support::{FakeProvider, FakeStep};
use pi_ai_types::{
    content::{AssistantContentPart, UserContent},
    message::AiMessage,
    model::{ModelId, ProviderId},
    stream::StopReason,
};
use pi_session::{SessionEntry, SessionHeader, SessionStore};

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
                AiMessage::User(user)
                    if user.content == UserContent::Text("hi".into())
            )
    ));
    assert!(matches!(
        &entries[2],
        SessionEntry::Message(entry)
            if matches!(
                &entry.message,
                AiMessage::Assistant(assistant)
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
                AiMessage::Assistant(assistant) if assistant.api == "fake-api"
            )
    ));
}

#[tokio::test]
async fn prompt_after_switch_leaf_persists_under_selected_branch() {
    let temp_dir = tempfile::tempdir().expect("temp dir should be created");
    let path = temp_dir.path().join("session.jsonl");
    let mut session =
        SessionStore::create(&path, session_header(temp_dir.path().to_string_lossy()))
            .expect("session should be created");
    session
        .append(SessionEntry::Message(message_entry(
            "root",
            None,
            AiMessage::User(pi_ai_types::message::UserMessage {
                content: UserContent::Text("root".into()),
                timestamp: 1,
            }),
        )))
        .expect("append root");
    session
        .append(SessionEntry::Message(message_entry(
            "left",
            Some("root"),
            AiMessage::Assistant(pi_ai_types::message::AssistantMessage {
                content: vec![AssistantContentPart::Text {
                    text: "left".into(),
                    text_signature: None,
                }],
                api: "fake".into(),
                provider: "fake".into(),
                model: "fake-model".into(),
                response_model: None,
                response_id: None,
                diagnostics: Vec::new(),
                usage: zero_usage(),
                stop_reason: StopReason::Stop,
                error_message: None,
                timestamp: 2,
            }),
        )))
        .expect("append left");
    session
        .append(SessionEntry::Message(message_entry(
            "right",
            Some("root"),
            AiMessage::Assistant(pi_ai_types::message::AssistantMessage {
                content: vec![AssistantContentPart::Text {
                    text: "right".into(),
                    text_signature: None,
                }],
                api: "fake".into(),
                provider: "fake".into(),
                model: "fake-model".into(),
                response_model: None,
                response_id: None,
                diagnostics: Vec::new(),
                usage: zero_usage(),
                stop_reason: StopReason::Stop,
                error_message: None,
                timestamp: 3,
            }),
        )))
        .expect("append right");
    session.switch_leaf("left").expect("switch to left branch");
    let provider = FakeProvider::new(vec![
        FakeStep::Text("continued".into()),
        FakeStep::Stop(StopReason::Stop),
    ]);
    let mut runtime = AgentRuntime::new(provider, session, fake_model(), Vec::new());

    runtime
        .prompt("continue selected branch")
        .await
        .expect("prompt should succeed");

    let entries = runtime.session().entries();
    let SessionEntry::Message(user_entry) = &entries[4] else {
        panic!("expected persisted user message");
    };
    let SessionEntry::Message(assistant_entry) = &entries[5] else {
        panic!("expected persisted assistant message");
    };
    assert_eq!(user_entry.parent_id.as_deref(), Some("left"));
    assert_eq!(
        assistant_entry.parent_id.as_deref(),
        Some(user_entry.id.as_str())
    );
}

fn fake_model() -> ModelId {
    ModelId {
        provider: ProviderId("fake".into()),
        id: "fake-model".into(),
    }
}

fn message_entry(
    id: &str,
    parent_id: Option<&str>,
    message: AiMessage,
) -> pi_session::MessageEntry {
    pi_session::MessageEntry {
        id: id.into(),
        parent_id: parent_id.map(str::to_owned),
        timestamp: "2026-05-10T00:00:01.000Z".into(),
        message,
    }
}

fn zero_usage() -> pi_ai_types::usage::Usage {
    pi_ai_types::usage::Usage {
        input: 0,
        output: 0,
        cache_read: 0,
        cache_write: 0,
        total_tokens: 0,
        cost: pi_ai_types::usage::UsageCost {
            input: 0.0,
            output: 0.0,
            cache_read: 0.0,
            cache_write: 0.0,
            total: 0.0,
        },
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
