use std::{
    pin::Pin,
    sync::Arc,
    task::{Context, Poll},
};

use async_trait::async_trait;
use futures::Stream;
use pi_agent_runtime::{AgentRuntime, RuntimeError, RuntimeEvent};
use pi_agent_types::{
    message::AgentMessage,
    model::{ModelId, ProviderId},
    provider::{
        ProviderClient, ProviderError, ProviderEvent, ProviderEventStream, ProviderRequest,
        StopReason,
    },
    session::SessionHeader,
    tool::ToolCall,
};
use pi_provider_fake::{FakeProvider, FakeStep};
use pi_session::SessionStore;
use serde_json::json;
use tempfile::TempDir;
use tokio::sync::Notify;

#[tokio::test]
async fn provider_error_returns_structured_runtime_error() {
    let provider = FakeProvider::new(vec![FakeStep::Error("provider failed".into())]);
    let (mut runtime, _temp_dir) = runtime(provider, "provider-error", Vec::new());

    let error = runtime
        .prompt("hi")
        .await
        .expect_err("provider error should fail the prompt");

    assert!(matches!(
        error,
        RuntimeError::Provider(provider_error)
            if provider_error.message == "provider failed"
                && provider_error.code.as_deref() == Some("fake_provider")
    ));
}

#[tokio::test]
async fn unknown_tool_becomes_tool_result_and_continues() {
    let tool_call = ToolCall {
        id: "call-unknown".into(),
        name: "missing".into(),
        arguments: serde_json::Map::new(),
        thought_signature: None,
    };
    let provider = FakeProvider::sequence(vec![
        vec![
            FakeStep::ToolCall(tool_call),
            FakeStep::Stop(StopReason::ToolUse),
        ],
        vec![
            FakeStep::Text("recovered".into()),
            FakeStep::Stop(StopReason::Stop),
        ],
    ]);
    let (mut runtime, _temp_dir) = runtime(provider, "unknown-tool", Vec::new());

    let events = runtime
        .prompt("use missing")
        .await
        .expect("unknown tools should be recoverable");

    assert!(events.iter().any(|event| matches!(
        event,
        RuntimeEvent::ToolResult { result }
            if result.call_id == "call-unknown"
                && result.name == "missing"
                && !result.success
                && result.content.contains("unknown tool")
    )));
    assert!(events.contains(&RuntimeEvent::AssistantText {
        text: "recovered".into()
    }));
    assert!(
        runtime
            .session()
            .active_messages()
            .expect("active messages should load")
            .iter()
            .any(|message| matches!(
                message,
                AgentMessage::ToolResult(result)
                    if result.tool_call_id == "call-unknown" && result.is_error
            ))
    );
}

#[tokio::test]
async fn max_tool_iteration_limit_is_enforced() {
    let tool_call = ToolCall {
        id: "call-loop".into(),
        name: "missing".into(),
        arguments: json!({}).as_object().expect("object").clone(),
        thought_signature: None,
    };
    let provider = FakeProvider::new(vec![
        FakeStep::ToolCall(tool_call),
        FakeStep::Stop(StopReason::ToolUse),
    ]);
    let (mut runtime, _temp_dir) = runtime(provider, "max-tools", Vec::new());
    runtime.set_max_tool_iterations(1);

    let error = runtime
        .prompt("loop")
        .await
        .expect_err("tool loop limit should stop repeated tool calls");

    assert!(matches!(
        error,
        RuntimeError::MaxToolIterations { max } if max == 1
    ));

    let messages = runtime
        .session()
        .active_messages()
        .expect("active messages should load after max iteration error");
    assert_eq!(messages.len(), 3);
    assert!(matches!(
        &messages[1],
        AgentMessage::Assistant(assistant)
            if assistant.content.iter().any(|part| matches!(
                part,
                pi_agent_types::content::AssistantContentPart::ToolCall(call)
                    if call.id == "call-loop"
            ))
    ));
    assert!(matches!(
        &messages[2],
        AgentMessage::ToolResult(result) if result.tool_call_id == "call-loop"
    ));
}

#[tokio::test]
async fn abort_handle_cancels_in_flight_provider_stream() {
    let provider = PendingProvider::default();
    let started = provider.started.clone();
    let temp_dir = tempfile::tempdir().expect("temp dir should be created");
    let path = temp_dir.path().join("session.jsonl");
    let session = SessionStore::create(
        &path,
        session_header("abort-pending", temp_dir.path().to_string_lossy()),
    )
    .expect("session should be created");
    let mut runtime = AgentRuntime::new(provider, session, fake_model(), Vec::new());
    let abort_handle = runtime.abort_handle();
    let started_notification = started.notified();

    let task = tokio::spawn(async move { runtime.prompt("hi").await });
    started_notification.await;
    abort_handle.abort();
    let error = task
        .await
        .expect("prompt task should not panic")
        .expect_err("aborted prompt should fail");

    assert!(matches!(error, RuntimeError::Aborted));
}

fn runtime(
    provider: FakeProvider,
    name: &str,
    tools: Vec<Box<dyn pi_tools::Tool>>,
) -> (AgentRuntime<FakeProvider>, TempDir) {
    let temp_dir = tempfile::tempdir().expect("temp dir should be created");
    let path = temp_dir.path().join("session.jsonl");
    let session = SessionStore::create(
        &path,
        session_header(name, temp_dir.path().to_string_lossy()),
    )
    .expect("session should be created");

    (
        AgentRuntime::new(provider, session, fake_model(), tools),
        temp_dir,
    )
}

fn fake_model() -> ModelId {
    ModelId {
        provider: ProviderId("fake".into()),
        id: "fake-model".into(),
    }
}

fn session_header(id: &str, cwd: impl Into<String>) -> SessionHeader {
    SessionHeader {
        version: Some(2),
        id: format!("session-runtime-{id}"),
        timestamp: "2026-05-10T00:00:00.000Z".into(),
        cwd: cwd.into(),
        parent_session: None,
    }
}

#[derive(Debug, Clone, Default)]
struct PendingProvider {
    started: Arc<Notify>,
}

#[async_trait]
impl ProviderClient for PendingProvider {
    async fn stream(
        &self,
        _request: ProviderRequest,
    ) -> Result<ProviderEventStream, ProviderError> {
        Ok(Box::pin(PendingProviderStream {
            started: self.started.clone(),
            did_notify: false,
        }))
    }
}

#[derive(Debug)]
struct PendingProviderStream {
    started: Arc<Notify>,
    did_notify: bool,
}

impl Stream for PendingProviderStream {
    type Item = Result<ProviderEvent, ProviderError>;

    fn poll_next(mut self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        if !self.did_notify {
            self.did_notify = true;
            self.started.notify_waiters();
        }
        Poll::Pending
    }
}
