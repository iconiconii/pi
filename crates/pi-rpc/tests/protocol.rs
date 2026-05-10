use async_trait::async_trait;
use pi_agent_runtime::RuntimeEvent;
use pi_agent_types::{
    model::{ModelId, ProviderId, ThinkingLevel},
    provider::StopReason,
};
use pi_rpc::{
    RpcCommand, RpcError, RpcHandler, RpcResponse, RpcResponseResult, RpcRuntime, RpcSessionState,
};
use serde_json::json;

#[test]
fn prompt_command_round_trips() {
    let command = RpcCommand::Prompt {
        id: Some("cmd-1".into()),
        message: "hello".into(),
    };

    let value = serde_json::to_value(&command).unwrap();

    assert_eq!(
        value,
        json!({
            "type": "prompt",
            "id": "cmd-1",
            "message": "hello"
        })
    );
    assert_eq!(
        serde_json::from_value::<RpcCommand>(value).unwrap(),
        command
    );
}

#[test]
fn get_state_command_round_trips() {
    let command = RpcCommand::GetState {
        id: Some("cmd-2".into()),
    };

    let value = serde_json::to_value(&command).unwrap();

    assert_eq!(
        value,
        json!({
            "type": "get_state",
            "id": "cmd-2"
        })
    );
    assert_eq!(
        serde_json::from_value::<RpcCommand>(value).unwrap(),
        command
    );
}

#[test]
fn abort_command_round_trips() {
    let command = RpcCommand::Abort {
        id: Some("cmd-3".into()),
    };

    let value = serde_json::to_value(&command).unwrap();

    assert_eq!(
        value,
        json!({
            "type": "abort",
            "id": "cmd-3"
        })
    );
    assert_eq!(
        serde_json::from_value::<RpcCommand>(value).unwrap(),
        command
    );
}

#[test]
fn success_response_round_trips() {
    let response = RpcResponse::success(
        Some("cmd-1".into()),
        RpcResponseResult::Prompt {
            events: vec![RuntimeEvent::Stop {
                reason: StopReason::Stop,
            }],
        },
    );

    let value = serde_json::to_value(&response).unwrap();

    assert_eq!(
        value,
        json!({
            "id": "cmd-1",
            "success": true,
            "result": {
                "type": "prompt",
                "events": [
                    { "type": "stop", "reason": "stop" }
                ]
            }
        })
    );
    assert_eq!(
        serde_json::from_value::<RpcResponse>(value).unwrap(),
        response
    );
}

#[test]
fn response_rejects_mismatched_success_body() {
    let value = json!({
        "id": "cmd-bad",
        "success": false,
        "result": {
            "type": "abort"
        }
    });

    assert!(serde_json::from_value::<RpcResponse>(value).is_err());
}

#[test]
fn error_response_round_trips() {
    let response = RpcResponse::error(
        Some("cmd-1".into()),
        RpcError::coded("failed", "runtime_error"),
    );

    let value = serde_json::to_value(&response).unwrap();

    assert_eq!(
        value,
        json!({
            "id": "cmd-1",
            "success": false,
            "error": {
                "message": "failed",
                "code": "runtime_error"
            }
        })
    );
    assert_eq!(
        serde_json::from_value::<RpcResponse>(value).unwrap(),
        response
    );
}

#[test]
fn runtime_event_round_trips() {
    let event = RuntimeEvent::AssistantText {
        text: "hello".into(),
    };

    let value = serde_json::to_value(&event).unwrap();

    assert_eq!(
        value,
        json!({
            "type": "assistant_text",
            "text": "hello"
        })
    );
    assert_eq!(
        serde_json::from_value::<RuntimeEvent>(value).unwrap(),
        event
    );
}

#[tokio::test]
async fn handler_dispatches_prompt_state_and_abort() {
    let mut handler = RpcHandler::new(RecordingRuntime::default());

    let prompt = handler
        .handle(RpcCommand::Prompt {
            id: Some("prompt-1".into()),
            message: "hello".into(),
        })
        .await;
    assert_eq!(
        prompt,
        RpcResponse::success(
            Some("prompt-1".into()),
            RpcResponseResult::Prompt {
                events: vec![RuntimeEvent::AssistantText {
                    text: "echo: hello".into()
                }]
            }
        )
    );

    let state = handler
        .handle(RpcCommand::GetState {
            id: Some("state-1".into()),
        })
        .await;
    assert_eq!(
        state,
        RpcResponse::success(
            Some("state-1".into()),
            RpcResponseResult::State {
                state: RpcSessionState {
                    session_id: "session-rpc".into(),
                    model: fake_model(),
                    thinking_level: ThinkingLevel::Medium,
                    message_count: 1,
                }
            }
        )
    );

    let abort = handler
        .handle(RpcCommand::Abort {
            id: Some("abort-1".into()),
        })
        .await;
    assert_eq!(
        abort,
        RpcResponse::success(Some("abort-1".into()), RpcResponseResult::Abort {})
    );
}

#[tokio::test]
async fn handler_maps_runtime_error_response() {
    let mut handler = RpcHandler::new(RecordingRuntime {
        fail_prompt: true,
        ..RecordingRuntime::default()
    });

    let response = handler
        .handle(RpcCommand::Prompt {
            id: Some("prompt-err".into()),
            message: "hello".into(),
        })
        .await;

    assert_eq!(
        response,
        RpcResponse::error(
            Some("prompt-err".into()),
            RpcError::coded("prompt failed", "prompt_failed")
        )
    );
}

#[derive(Debug, Default)]
struct RecordingRuntime {
    messages: Vec<String>,
    aborted: bool,
    fail_prompt: bool,
}

#[async_trait]
impl RpcRuntime for RecordingRuntime {
    async fn prompt(&mut self, message: String) -> Result<Vec<RuntimeEvent>, RpcError> {
        if self.fail_prompt {
            return Err(RpcError::coded("prompt failed", "prompt_failed"));
        }
        self.messages.push(message.clone());
        Ok(vec![RuntimeEvent::AssistantText {
            text: format!("echo: {message}"),
        }])
    }

    async fn state(&self) -> Result<RpcSessionState, RpcError> {
        Ok(RpcSessionState {
            session_id: "session-rpc".into(),
            model: fake_model(),
            thinking_level: ThinkingLevel::Medium,
            message_count: self.messages.len(),
        })
    }

    async fn abort(&mut self) -> Result<(), RpcError> {
        self.aborted = true;
        Ok(())
    }
}

fn fake_model() -> ModelId {
    ModelId {
        provider: ProviderId("fake".into()),
        id: "fake-model".into(),
    }
}
