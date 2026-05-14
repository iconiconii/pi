use async_trait::async_trait;
use pi_ai_types::{
    model::{ModelId, ProviderId, ThinkingLevel},
    runtime::RuntimeEvent,
};
use pi_rpc::types::{RpcCompactedResult, RpcTreeRow, RpcTreeRowKind};
use pi_rpc::{
    RpcCommand, RpcError, RpcHandler, RpcOutput, RpcPromptResult, RpcResponse, RpcResponseResult,
    RpcRuntime, RpcSessionState,
};
use serde_json::json;

#[test]
fn prompt_command_round_trips() {
    let command = RpcCommand::Prompt {
        id: Some("1".into()),
        message: "hello".into(),
    };

    let value = serde_json::to_value(&command).unwrap();

    assert_eq!(
        value,
        json!({
            "type": "prompt",
            "id": "1",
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
        id: Some("2".into()),
    };

    let value = serde_json::to_value(&command).unwrap();

    assert_eq!(
        value,
        json!({
            "type": "get_state",
            "id": "2"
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
        id: Some("3".into()),
    };

    let value = serde_json::to_value(&command).unwrap();

    assert_eq!(
        value,
        json!({
            "type": "abort",
            "id": "3"
        })
    );
    assert_eq!(
        serde_json::from_value::<RpcCommand>(value).unwrap(),
        command
    );
}

#[test]
fn shutdown_command_round_trips() {
    let command = RpcCommand::Shutdown {
        id: Some("4".into()),
    };

    let value = serde_json::to_value(&command).unwrap();

    assert_eq!(
        value,
        json!({
            "type": "shutdown",
            "id": "4"
        })
    );
    assert_eq!(
        serde_json::from_value::<RpcCommand>(value).unwrap(),
        command
    );
}

#[test]
fn get_tree_command_round_trips() {
    let command = RpcCommand::GetTree {
        id: Some("5".into()),
    };

    let value = serde_json::to_value(&command).unwrap();

    assert_eq!(
        value,
        json!({
            "type": "get_tree",
            "id": "5"
        })
    );
    assert_eq!(
        serde_json::from_value::<RpcCommand>(value).unwrap(),
        command
    );
}

#[test]
fn switch_leaf_command_round_trips() {
    let command = RpcCommand::SwitchLeaf {
        id: Some("6".into()),
        entry_id: "leaf-2".into(),
    };

    let value = serde_json::to_value(&command).unwrap();

    assert_eq!(
        value,
        json!({
            "type": "switch_leaf",
            "id": "6",
            "entryId": "leaf-2"
        })
    );
    assert_eq!(
        serde_json::from_value::<RpcCommand>(value).unwrap(),
        command
    );
}

#[test]
fn compact_command_round_trips() {
    let command = RpcCommand::Compact {
        id: Some("7".into()),
        instructions: Some("Preserve file edits.".into()),
    };

    let value = serde_json::to_value(&command).unwrap();

    assert_eq!(
        value,
        json!({
            "type": "compact",
            "id": "7",
            "instructions": "Preserve file edits."
        })
    );
    assert_eq!(
        serde_json::from_value::<RpcCommand>(value).unwrap(),
        command
    );
}

#[test]
fn ready_output_round_trips() {
    let output = RpcOutput::Ready {
        protocol: "pi-rpc-v0".into(),
    };

    let value = serde_json::to_value(&output).unwrap();

    assert_eq!(
        value,
        json!({
            "type": "ready",
            "protocol": "pi-rpc-v0"
        })
    );
    assert_eq!(serde_json::from_value::<RpcOutput>(value).unwrap(), output);
}

#[test]
fn event_output_round_trips() {
    let output = RpcOutput::Event {
        id: Some("1".into()),
        event: RuntimeEvent::AssistantText {
            text: "hello".into(),
        },
    };

    let value = serde_json::to_value(&output).unwrap();

    assert_eq!(
        value,
        json!({
            "type": "event",
            "id": "1",
            "event": {
                "type": "assistant_text",
                "text": "hello"
            }
        })
    );
    assert_eq!(serde_json::from_value::<RpcOutput>(value).unwrap(), output);
}

#[test]
fn success_response_output_round_trips() {
    let output = RpcOutput::Response(RpcResponse::success(
        Some("1".into()),
        RpcResponseResult::Prompt {
            session_id: "session-1".into(),
        },
    ));

    let value = serde_json::to_value(&output).unwrap();

    assert_eq!(
        value,
        json!({
            "type": "response",
            "id": "1",
            "success": true,
            "result": {
                "type": "prompt",
                "sessionId": "session-1"
            }
        })
    );
    assert_eq!(serde_json::from_value::<RpcOutput>(value).unwrap(), output);
}

#[test]
fn tree_response_output_round_trips() {
    let output = RpcOutput::Response(RpcResponse::success(
        Some("tree-1".into()),
        RpcResponseResult::Tree {
            rows: vec![sample_tree_row()],
        },
    ));

    let value = serde_json::to_value(&output).unwrap();

    assert_eq!(
        value,
        json!({
            "type": "response",
            "id": "tree-1",
            "success": true,
            "result": {
                "type": "tree",
                "rows": [{
                    "entryId": "root",
                    "parentId": null,
                    "depth": 0,
                    "kind": "message",
                    "label": "Root",
                    "timestamp": "2026-05-12T00:00:00.000Z",
                    "onActivePath": true
                }]
            }
        })
    );
    assert_eq!(serde_json::from_value::<RpcOutput>(value).unwrap(), output);
}

#[test]
fn compacted_response_output_round_trips() {
    let output = RpcOutput::Response(RpcResponse::success(
        Some("compact-1".into()),
        RpcResponseResult::Compacted {
            entry_id: "cmp-1".into(),
            first_kept_entry_id: "msg-7".into(),
            tokens_before: 2048,
        },
    ));

    let value = serde_json::to_value(&output).unwrap();

    assert_eq!(
        value,
        json!({
            "type": "response",
            "id": "compact-1",
            "success": true,
            "result": {
                "type": "compacted",
                "entryId": "cmp-1",
                "firstKeptEntryId": "msg-7",
                "tokensBefore": 2048
            }
        })
    );
    assert_eq!(serde_json::from_value::<RpcOutput>(value).unwrap(), output);
}

#[test]
fn response_output_rejects_mismatched_success_body() {
    let value = json!({
        "type": "response",
        "id": "cmd-bad",
        "success": false,
        "result": {
            "type": "abort"
        }
    });

    assert!(serde_json::from_value::<RpcResponse>(value).is_err());
}

#[test]
fn error_response_output_round_trips() {
    let output = RpcOutput::Response(RpcResponse::error(
        Some("bad".into()),
        RpcError::coded("unknown command", "unknown_command"),
    ));

    let value = serde_json::to_value(&output).unwrap();

    assert_eq!(
        value,
        json!({
            "type": "response",
            "id": "bad",
            "success": false,
            "error": {
                "message": "unknown command",
                "code": "unknown_command"
            }
        })
    );
    assert_eq!(serde_json::from_value::<RpcOutput>(value).unwrap(), output);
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

#[test]
fn state_serializes_tui_fields() {
    let state = RpcSessionState {
        session_id: "session-rpc".into(),
        model: fake_model(),
        thinking_level: ThinkingLevel::Medium,
        message_count: 1,
        protocol_version: Some("pi-rpc-v0".into()),
        session_path: Some("/tmp/session.jsonl".into()),
        cwd: Some("/tmp/project".into()),
        provider_id: Some("openai".into()),
        model_id: Some("gpt-5".into()),
        tool_names: vec!["bash".into()],
        active_prompt: Some(false),
    };

    let value = serde_json::to_value(state).unwrap();

    assert_eq!(value["protocolVersion"], "pi-rpc-v0");
    assert_eq!(value["sessionPath"], "/tmp/session.jsonl");
    assert_eq!(value["cwd"], "/tmp/project");
    assert_eq!(value["providerId"], "openai");
    assert_eq!(value["modelId"], "gpt-5");
    assert_eq!(value["toolNames"], json!(["bash"]));
    assert_eq!(value["activePrompt"], false);
}

#[tokio::test]
async fn handler_dispatches_prompt_state_and_abort() {
    let mut handler = RpcHandler::new(RecordingRuntime::default());

    let prompt = handle_collect(
        &mut handler,
        RpcCommand::Prompt {
            id: Some("prompt-1".into()),
            message: "hello".into(),
        },
    )
    .await;
    assert_eq!(
        prompt,
        vec![
            RpcOutput::Event {
                id: Some("prompt-1".into()),
                event: RuntimeEvent::AssistantText {
                    text: "echo: hello".into()
                },
            },
            RpcOutput::Response(RpcResponse::success(
                Some("prompt-1".into()),
                RpcResponseResult::Prompt {
                    session_id: "session-rpc".into(),
                },
            )),
        ]
    );

    let state = handle_collect(
        &mut handler,
        RpcCommand::GetState {
            id: Some("state-1".into()),
        },
    )
    .await;
    assert_eq!(
        state,
        vec![RpcOutput::Response(RpcResponse::success(
            Some("state-1".into()),
            RpcResponseResult::State {
                state: Box::new(basic_state(1))
            }
        ))]
    );

    let abort = handle_collect(
        &mut handler,
        RpcCommand::Abort {
            id: Some("abort-1".into()),
        },
    )
    .await;
    assert_eq!(
        abort,
        vec![RpcOutput::Response(RpcResponse::success(
            Some("abort-1".into()),
            RpcResponseResult::Abort {}
        ))]
    );

    let shutdown = handle_collect(
        &mut handler,
        RpcCommand::Shutdown {
            id: Some("shutdown-1".into()),
        },
    )
    .await;
    assert_eq!(
        shutdown,
        vec![RpcOutput::Response(RpcResponse::success(
            Some("shutdown-1".into()),
            RpcResponseResult::Shutdown {}
        ))]
    );
}

#[tokio::test]
async fn handler_maps_runtime_error_response() {
    let mut handler = RpcHandler::new(RecordingRuntime {
        fail_prompt: true,
        ..RecordingRuntime::default()
    });

    let response = handle_collect(
        &mut handler,
        RpcCommand::Prompt {
            id: Some("prompt-err".into()),
            message: "hello".into(),
        },
    )
    .await;

    assert_eq!(
        response,
        vec![RpcOutput::Response(RpcResponse::error(
            Some("prompt-err".into()),
            RpcError::coded("prompt failed", "prompt_failed")
        ))]
    );
}

#[tokio::test]
async fn handler_dispatches_tree_switch_leaf_and_compact() {
    let mut handler = RpcHandler::new(RecordingRuntime::default());

    let tree = handle_collect(
        &mut handler,
        RpcCommand::GetTree {
            id: Some("tree-1".into()),
        },
    )
    .await;
    assert_eq!(
        tree,
        vec![RpcOutput::Response(RpcResponse::success(
            Some("tree-1".into()),
            RpcResponseResult::Tree {
                rows: vec![sample_tree_row()]
            }
        ))]
    );

    let switch_leaf = handle_collect(
        &mut handler,
        RpcCommand::SwitchLeaf {
            id: Some("switch-1".into()),
            entry_id: "leaf-2".into(),
        },
    )
    .await;
    assert_eq!(
        switch_leaf,
        vec![RpcOutput::Response(RpcResponse::success(
            Some("switch-1".into()),
            RpcResponseResult::SwitchLeaf {}
        ))]
    );

    let compact = handle_collect(
        &mut handler,
        RpcCommand::Compact {
            id: Some("compact-1".into()),
            instructions: Some("Keep the latest tool changes.".into()),
        },
    )
    .await;
    assert_eq!(
        compact,
        vec![RpcOutput::Response(RpcResponse::success(
            Some("compact-1".into()),
            RpcResponseResult::Compacted {
                entry_id: "cmp-1".into(),
                first_kept_entry_id: "leaf-2".into(),
                tokens_before: 2048,
            }
        ))]
    );
}

#[derive(Debug, Default)]
struct RecordingRuntime {
    messages: Vec<String>,
    aborted: bool,
    fail_prompt: bool,
    active_leaf: Option<String>,
}

#[async_trait(?Send)]
impl RpcRuntime for RecordingRuntime {
    async fn prompt<F>(&mut self, message: String, mut sink: F) -> Result<RpcPromptResult, RpcError>
    where
        F: FnMut(RuntimeEvent) -> Result<(), RpcError> + Send,
    {
        if self.fail_prompt {
            return Err(RpcError::coded("prompt failed", "prompt_failed"));
        }
        self.messages.push(message.clone());
        sink(RuntimeEvent::AssistantText {
            text: format!("echo: {message}"),
        })?;
        Ok(RpcPromptResult {
            session_id: "session-rpc".into(),
        })
    }

    async fn state(&self) -> Result<RpcSessionState, RpcError> {
        Ok(RpcSessionState {
            session_id: "session-rpc".into(),
            model: fake_model(),
            thinking_level: ThinkingLevel::Medium,
            message_count: self.messages.len(),
            protocol_version: None,
            session_path: None,
            cwd: None,
            provider_id: None,
            model_id: None,
            tool_names: Vec::new(),
            active_prompt: None,
        })
    }

    async fn abort(&mut self) -> Result<(), RpcError> {
        self.aborted = true;
        Ok(())
    }

    async fn tree(&self) -> Result<Vec<RpcTreeRow>, RpcError> {
        Ok(vec![sample_tree_row()])
    }

    async fn switch_leaf(&mut self, entry_id: String) -> Result<(), RpcError> {
        self.active_leaf = Some(entry_id);
        Ok(())
    }

    async fn compact(
        &mut self,
        _instructions: Option<String>,
    ) -> Result<RpcCompactedResult, RpcError> {
        Ok(RpcCompactedResult {
            entry_id: "cmp-1".into(),
            first_kept_entry_id: self.active_leaf.clone().unwrap_or_else(|| "root".into()),
            tokens_before: 2048,
        })
    }
}

fn fake_model() -> ModelId {
    ModelId {
        provider: ProviderId("fake".into()),
        id: "fake-model".into(),
    }
}

fn basic_state(message_count: usize) -> RpcSessionState {
    RpcSessionState {
        session_id: "session-rpc".into(),
        model: fake_model(),
        thinking_level: ThinkingLevel::Medium,
        message_count,
        protocol_version: None,
        session_path: None,
        cwd: None,
        provider_id: None,
        model_id: None,
        tool_names: Vec::new(),
        active_prompt: None,
    }
}

fn sample_tree_row() -> RpcTreeRow {
    RpcTreeRow {
        entry_id: "root".into(),
        parent_id: None,
        depth: 0,
        kind: RpcTreeRowKind::Message,
        label: Some("Root".into()),
        timestamp: "2026-05-12T00:00:00.000Z".into(),
        on_active_path: true,
    }
}

async fn handle_collect<R>(handler: &mut RpcHandler<R>, command: RpcCommand) -> Vec<RpcOutput>
where
    R: RpcRuntime,
{
    let mut outputs = Vec::new();
    handler
        .handle(command, |output| {
            outputs.push(output);
            Ok(())
        })
        .await
        .unwrap();
    outputs
}
