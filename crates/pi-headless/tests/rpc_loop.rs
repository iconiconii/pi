use std::{
    future::Future,
    pin::Pin,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use pi_ai_types::{
    model::{ModelId, ProviderId, ThinkingLevel},
    runtime::RuntimeEvent,
};
use pi_headless::rpc_loop::run_rpc_loop;
use pi_rpc::{
    RpcActiveAbort, RpcCompactedResult, RpcError, RpcOutput, RpcPromptResult, RpcResponse,
    RpcResponseResult, RpcRuntime, RpcSessionState, RpcTreeRow, RpcTreeRowKind,
};

#[tokio::test]
async fn emits_ready_on_start() {
    let outputs = run_loop("").await;

    assert_eq!(
        outputs,
        vec![RpcOutput::Ready {
            protocol: "pi-rpc-v0".into()
        }]
    );
}

#[tokio::test]
async fn handles_prompt_and_emits_event_before_response() {
    let outputs =
        run_loop(r#"{"type":"prompt","id":"prompt-1","message":"hello"}"#.to_owned() + "\n").await;

    assert_eq!(
        outputs,
        vec![
            RpcOutput::Ready {
                protocol: "pi-rpc-v0".into()
            },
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
}

#[tokio::test]
async fn handles_get_state() {
    let outputs = run_loop(
        r#"{"type":"prompt","id":"prompt-1","message":"hello"}"#.to_owned()
            + "\n"
            + r#"{"type":"get_state","id":"state-1"}"#
            + "\n",
    )
    .await;

    assert_eq!(
        outputs.last(),
        Some(&RpcOutput::Response(RpcResponse::success(
            Some("state-1".into()),
            RpcResponseResult::State {
                state: Box::new(rpc_state(1))
            },
        )))
    );
}

#[tokio::test]
async fn handles_get_tree() {
    let outputs = run_loop(r#"{"type":"get_tree","id":"tree-1"}"#.to_owned() + "\n").await;

    assert_eq!(
        outputs,
        vec![
            RpcOutput::Ready {
                protocol: "pi-rpc-v0".into()
            },
            RpcOutput::Response(RpcResponse::success(
                Some("tree-1".into()),
                RpcResponseResult::Tree {
                    rows: vec![sample_tree_row(true)]
                },
            )),
        ]
    );
}

#[tokio::test]
async fn handles_switch_leaf_then_compact() {
    let outputs = run_loop(
        r#"{"type":"switch_leaf","id":"switch-1","entryId":"leaf-2"}"#.to_owned()
            + "\n"
            + r#"{"type":"compact","id":"compact-1","instructions":"keep latest"}"#
            + "\n",
    )
    .await;

    assert_eq!(
        outputs,
        vec![
            RpcOutput::Ready {
                protocol: "pi-rpc-v0".into()
            },
            RpcOutput::Response(RpcResponse::success(
                Some("switch-1".into()),
                RpcResponseResult::SwitchLeaf {},
            )),
            RpcOutput::Response(RpcResponse::success(
                Some("compact-1".into()),
                RpcResponseResult::Compacted {
                    entry_id: "cmp-1".into(),
                    first_kept_entry_id: "leaf-2".into(),
                    tokens_before: 2048,
                },
            )),
        ]
    );
}

#[tokio::test]
async fn handles_malformed_json_as_structured_error() {
    let outputs = run_loop("{not-json}\n").await;

    assert_eq!(
        outputs,
        vec![
            RpcOutput::Ready {
                protocol: "pi-rpc-v0".into()
            },
            RpcOutput::Response(RpcResponse::error(
                None,
                RpcError::coded("malformed JSON command", "malformed_json"),
            )),
        ]
    );
}

#[tokio::test]
async fn malformed_json_response_does_not_kill_loop() {
    let outputs =
        run_loop("{not-json}\n{\"type\":\"get_state\",\"id\":\"state-after-bad-json\"}\n").await;

    assert_eq!(
        outputs,
        vec![
            RpcOutput::Ready {
                protocol: "pi-rpc-v0".into()
            },
            RpcOutput::Response(RpcResponse::error(
                None,
                RpcError::coded("malformed JSON command", "malformed_json"),
            )),
            RpcOutput::Response(RpcResponse::success(
                Some("state-after-bad-json".into()),
                RpcResponseResult::State {
                    state: Box::new(rpc_state(0))
                },
            )),
        ]
    );
}

#[tokio::test]
async fn handles_unknown_command_as_structured_error() {
    let outputs = run_loop(r#"{"type":"does_not_exist","id":"cmd-1"}"#.to_owned() + "\n").await;

    assert_eq!(
        outputs,
        vec![
            RpcOutput::Ready {
                protocol: "pi-rpc-v0".into()
            },
            RpcOutput::Response(RpcResponse::error(
                Some("cmd-1".into()),
                RpcError::coded("unknown command", "unknown_command"),
            )),
        ]
    );
}

#[tokio::test]
async fn unknown_command_response_does_not_kill_loop() {
    let outputs = run_loop(
        r#"{"type":"does_not_exist","id":"cmd-1"}"#.to_owned()
            + "\n"
            + r#"{"type":"get_state","id":"state-after-unknown"}"#
            + "\n",
    )
    .await;

    assert_eq!(
        outputs,
        vec![
            RpcOutput::Ready {
                protocol: "pi-rpc-v0".into()
            },
            RpcOutput::Response(RpcResponse::error(
                Some("cmd-1".into()),
                RpcError::coded("unknown command", "unknown_command"),
            )),
            RpcOutput::Response(RpcResponse::success(
                Some("state-after-unknown".into()),
                RpcResponseResult::State {
                    state: Box::new(rpc_state(0))
                },
            )),
        ]
    );
}

#[tokio::test]
async fn invalid_known_command_shape_returns_structured_error_with_id() {
    let outputs = run_loop(r#"{"type":"prompt","id":"bad"}"#.to_owned() + "\n").await;

    assert_eq!(
        outputs,
        vec![
            RpcOutput::Ready {
                protocol: "pi-rpc-v0".into()
            },
            RpcOutput::Response(RpcResponse::error(
                Some("bad".into()),
                RpcError::coded("invalid command", "invalid_command"),
            )),
        ]
    );
}

#[tokio::test]
async fn handles_abort() {
    let outputs = run_loop(r#"{"type":"abort","id":"abort-1"}"#.to_owned() + "\n").await;

    assert_eq!(
        outputs,
        vec![
            RpcOutput::Ready {
                protocol: "pi-rpc-v0".into()
            },
            RpcOutput::Response(RpcResponse::success(
                Some("abort-1".into()),
                RpcResponseResult::Abort {},
            )),
        ]
    );
}

#[tokio::test]
async fn aborts_active_prompt_before_prompt_completion() {
    let outputs = tokio::time::timeout(
        Duration::from_secs(1),
        run_loop_with_runtime(
            SlowAbortRuntime::default(),
            r#"{"type":"prompt","id":"prompt-1","message":"slow"}"#.to_owned()
                + "\n"
                + r#"{"type":"abort","id":"abort-1"}"#
                + "\n",
        ),
    )
    .await
    .expect("active abort should not deadlock");

    assert!(outputs.iter().any(|output| {
        output
            == &RpcOutput::Event {
                id: Some("prompt-1".into()),
                event: RuntimeEvent::AssistantText {
                    text: "started: slow".into(),
                },
            }
    }));
    let abort_position = outputs
        .iter()
        .position(|output| {
            output
                == &RpcOutput::Response(RpcResponse::success(
                    Some("abort-1".into()),
                    RpcResponseResult::Abort {},
                ))
        })
        .expect("abort response should be emitted");
    let prompt_error_position = outputs
        .iter()
        .position(|output| {
            output
                == &RpcOutput::Response(RpcResponse::error(
                    Some("prompt-1".into()),
                    RpcError::coded("aborted", "aborted"),
                ))
        })
        .expect("prompt should finish with aborted error");
    assert!(abort_position < prompt_error_position);
}

#[tokio::test]
async fn returns_busy_for_concurrent_prompt_request() {
    let outputs = tokio::time::timeout(
        Duration::from_secs(1),
        run_loop_with_runtime(
            SlowAbortRuntime::default(),
            r#"{"type":"prompt","id":"prompt-1","message":"slow"}"#.to_owned()
                + "\n"
                + r#"{"type":"prompt","id":"prompt-2","message":"second"}"#
                + "\n"
                + r#"{"type":"abort","id":"abort-1"}"#
                + "\n",
        ),
    )
    .await
    .expect("busy response and abort should not deadlock");

    assert!(outputs.iter().any(|output| {
        output
            == &RpcOutput::Response(RpcResponse::error(
                Some("prompt-2".into()),
                RpcError::coded("prompt already in progress", "busy"),
            ))
    }));
    assert!(outputs.iter().any(|output| {
        output
            == &RpcOutput::Response(RpcResponse::success(
                Some("abort-1".into()),
                RpcResponseResult::Abort {},
            ))
    }));
}

#[tokio::test]
async fn returns_busy_for_switch_leaf_and_compact_during_active_prompt() {
    let outputs = tokio::time::timeout(
        Duration::from_secs(1),
        run_loop_with_runtime(
            SlowAbortRuntime::default(),
            r#"{"type":"prompt","id":"prompt-1","message":"slow"}"#.to_owned()
                + "\n"
                + r#"{"type":"switch_leaf","id":"switch-1","entryId":"leaf-2"}"#
                + "\n"
                + r#"{"type":"compact","id":"compact-1"}"#
                + "\n"
                + r#"{"type":"abort","id":"abort-1"}"#
                + "\n",
        ),
    )
    .await
    .expect("busy responses and abort should not deadlock");

    assert!(outputs.iter().any(|output| {
        output
            == &RpcOutput::Response(RpcResponse::error(
                Some("switch-1".into()),
                RpcError::coded("prompt already in progress", "busy"),
            ))
    }));
    assert!(outputs.iter().any(|output| {
        output
            == &RpcOutput::Response(RpcResponse::error(
                Some("compact-1".into()),
                RpcError::coded("prompt already in progress", "busy"),
            ))
    }));
}

#[tokio::test]
async fn exits_on_shutdown() {
    let outputs = run_loop(
        r#"{"type":"shutdown","id":"shutdown-1"}"#.to_owned()
            + "\n"
            + r#"{"type":"get_state","id":"state-after-shutdown"}"#
            + "\n",
    )
    .await;

    assert_eq!(
        outputs,
        vec![
            RpcOutput::Ready {
                protocol: "pi-rpc-v0".into()
            },
            RpcOutput::Response(RpcResponse::success(
                Some("shutdown-1".into()),
                RpcResponseResult::Shutdown {},
            )),
        ]
    );
}

#[tokio::test]
async fn keeps_command_level_errors_inside_responses_without_killing_loop() {
    let outputs = run_loop_with_runtime(
        RecordingRuntime {
            fail_prompt: true,
            ..RecordingRuntime::default()
        },
        r#"{"type":"prompt","id":"prompt-err","message":"hello"}"#.to_owned()
            + "\n"
            + r#"{"type":"get_state","id":"state-after-error"}"#
            + "\n",
    )
    .await;

    assert_eq!(
        outputs,
        vec![
            RpcOutput::Ready {
                protocol: "pi-rpc-v0".into()
            },
            RpcOutput::Response(RpcResponse::error(
                Some("prompt-err".into()),
                RpcError::coded("prompt failed", "prompt_failed"),
            )),
            RpcOutput::Response(RpcResponse::success(
                Some("state-after-error".into()),
                RpcResponseResult::State {
                    state: Box::new(rpc_state(0))
                },
            )),
        ]
    );
}

async fn run_loop(input: impl Into<String>) -> Vec<RpcOutput> {
    run_loop_with_runtime(RecordingRuntime::default(), input).await
}

async fn run_loop_with_runtime(
    runtime: impl RpcRuntime,
    input: impl Into<String>,
) -> Vec<RpcOutput> {
    let input = input.into().into_bytes();
    let input = tokio::io::BufReader::new(input.as_slice());
    let mut output = Vec::new();

    run_rpc_loop(runtime, input, &mut output).await.unwrap();

    output
        .split(|byte| *byte == b'\n')
        .filter(|line| !line.is_empty())
        .map(|line| serde_json::from_slice::<RpcOutput>(line).unwrap())
        .collect()
}

#[derive(Debug, Default)]
struct RecordingRuntime {
    messages: Vec<String>,
    aborted: bool,
    fail_prompt: bool,
    active_leaf: Option<String>,
}

impl RpcRuntime for RecordingRuntime {
    fn prompt<'life0, 'async_trait, F>(
        &'life0 mut self,
        message: String,
        mut sink: F,
    ) -> Pin<Box<dyn Future<Output = Result<RpcPromptResult, RpcError>> + 'async_trait>>
    where
        F: FnMut(RuntimeEvent) -> Result<(), RpcError> + Send + 'async_trait,
        'life0: 'async_trait,
        Self: 'async_trait,
    {
        Box::pin(async move {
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
        })
    }

    fn state<'life0, 'async_trait>(
        &'life0 self,
    ) -> Pin<Box<dyn Future<Output = Result<RpcSessionState, RpcError>> + 'async_trait>>
    where
        'life0: 'async_trait,
        Self: Sync + 'async_trait,
    {
        Box::pin(async move { Ok(rpc_state(self.messages.len())) })
    }

    fn abort<'life0, 'async_trait>(
        &'life0 mut self,
    ) -> Pin<Box<dyn Future<Output = Result<(), RpcError>> + 'async_trait>>
    where
        'life0: 'async_trait,
        Self: 'async_trait,
    {
        Box::pin(async move {
            self.aborted = true;
            Ok(())
        })
    }

    fn tree<'life0, 'async_trait>(
        &'life0 self,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<RpcTreeRow>, RpcError>> + 'async_trait>>
    where
        'life0: 'async_trait,
        Self: Sync + 'async_trait,
    {
        let on_active_path = self.active_leaf.is_none();
        Box::pin(async move { Ok(vec![sample_tree_row(on_active_path)]) })
    }

    fn switch_leaf<'life0, 'async_trait>(
        &'life0 mut self,
        entry_id: String,
    ) -> Pin<Box<dyn Future<Output = Result<(), RpcError>> + 'async_trait>>
    where
        'life0: 'async_trait,
        Self: 'async_trait,
    {
        Box::pin(async move {
            self.active_leaf = Some(entry_id);
            Ok(())
        })
    }

    fn compact<'life0, 'async_trait>(
        &'life0 mut self,
        _instructions: Option<String>,
    ) -> Pin<Box<dyn Future<Output = Result<RpcCompactedResult, RpcError>> + 'async_trait>>
    where
        'life0: 'async_trait,
        Self: 'async_trait,
    {
        Box::pin(async move {
            Ok(RpcCompactedResult {
                entry_id: "cmp-1".into(),
                first_kept_entry_id: self.active_leaf.clone().unwrap_or_else(|| "root".into()),
                tokens_before: 2048,
            })
        })
    }
}

#[derive(Debug, Default)]
struct SlowAbortRuntime {
    aborted: Arc<AtomicBool>,
}

impl RpcRuntime for SlowAbortRuntime {
    fn prompt<'life0, 'async_trait, F>(
        &'life0 mut self,
        message: String,
        mut sink: F,
    ) -> Pin<Box<dyn Future<Output = Result<RpcPromptResult, RpcError>> + 'async_trait>>
    where
        F: FnMut(RuntimeEvent) -> Result<(), RpcError> + Send + 'async_trait,
        'life0: 'async_trait,
        Self: 'async_trait,
    {
        let aborted = Arc::clone(&self.aborted);
        Box::pin(async move {
            sink(RuntimeEvent::AssistantText {
                text: format!("started: {message}"),
            })?;

            while !aborted.load(Ordering::SeqCst) {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }

            Err(RpcError::coded("aborted", "aborted"))
        })
    }

    fn state<'life0, 'async_trait>(
        &'life0 self,
    ) -> Pin<Box<dyn Future<Output = Result<RpcSessionState, RpcError>> + 'async_trait>>
    where
        'life0: 'async_trait,
        Self: Sync + 'async_trait,
    {
        Box::pin(async move { Ok(rpc_state(0)) })
    }

    fn abort<'life0, 'async_trait>(
        &'life0 mut self,
    ) -> Pin<Box<dyn Future<Output = Result<(), RpcError>> + 'async_trait>>
    where
        'life0: 'async_trait,
        Self: 'async_trait,
    {
        Box::pin(async move {
            self.aborted.store(true, Ordering::SeqCst);
            Ok(())
        })
    }

    fn tree<'life0, 'async_trait>(
        &'life0 self,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<RpcTreeRow>, RpcError>> + 'async_trait>>
    where
        'life0: 'async_trait,
        Self: Sync + 'async_trait,
    {
        Box::pin(async move {
            Err(RpcError::coded(
                "command get_tree is not supported by this runtime",
                "not_supported",
            ))
        })
    }

    fn switch_leaf<'life0, 'async_trait>(
        &'life0 mut self,
        _entry_id: String,
    ) -> Pin<Box<dyn Future<Output = Result<(), RpcError>> + 'async_trait>>
    where
        'life0: 'async_trait,
        Self: 'async_trait,
    {
        Box::pin(async move {
            Err(RpcError::coded(
                "command switch_leaf is not supported by this runtime",
                "not_supported",
            ))
        })
    }

    fn compact<'life0, 'async_trait>(
        &'life0 mut self,
        _instructions: Option<String>,
    ) -> Pin<Box<dyn Future<Output = Result<RpcCompactedResult, RpcError>> + 'async_trait>>
    where
        'life0: 'async_trait,
        Self: 'async_trait,
    {
        Box::pin(async move {
            Err(RpcError::coded(
                "command compact is not supported by this runtime",
                "not_supported",
            ))
        })
    }

    fn active_abort(&self) -> Option<RpcActiveAbort> {
        let aborted = Arc::clone(&self.aborted);
        Some(RpcActiveAbort::new(move || {
            aborted.store(true, Ordering::SeqCst);
        }))
    }
}

fn fake_model() -> ModelId {
    ModelId {
        provider: ProviderId("fake".into()),
        id: "fake-model".into(),
    }
}

fn rpc_state(message_count: usize) -> RpcSessionState {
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

fn sample_tree_row(on_active_path: bool) -> RpcTreeRow {
    RpcTreeRow {
        entry_id: "root".into(),
        parent_id: None,
        depth: 0,
        kind: RpcTreeRowKind::Message,
        label: Some("Root".into()),
        timestamp: "2026-05-12T00:00:00.000Z".into(),
        on_active_path,
    }
}
