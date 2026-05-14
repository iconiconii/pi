use std::{collections::BTreeMap, fs, sync::Arc, time::Duration};

use async_trait::async_trait;
use futures::future;
use pi_agent_runtime::{AgentRuntime, RuntimeError};
use pi_ai_provider::{ProviderClient, ProviderError, ProviderEventStream, ProviderRequest};
use pi_ai_types::model::{ModelId, ProviderId};
use pi_ai_types::{model::ThinkingLevel, runtime::RuntimeEvent};
use pi_app_config::PathEnv;
use pi_app_core::{
    CoreCompactionResult, CoreConfig, CoreConfigOptions, CoreMockArg, PromptRunOptions,
    SessionSelection, prepare_prompt_run,
};
use pi_session::{SessionHeader, SessionStore};
use pi_tui::{
    error::TuiError,
    runtime_task::{RuntimeController, RuntimeTaskMessage, spawn_join_monitor},
};
use tokio::sync::Notify;

struct CoreFixture {
    temp: tempfile::TempDir,
}

impl CoreFixture {
    fn new() -> Self {
        let temp = tempfile::tempdir().expect("create temp dir");
        fs::create_dir(temp.path().join("agent")).expect("create agent dir");
        fs::create_dir(temp.path().join("project")).expect("create project dir");
        Self { temp }
    }

    fn config(&self) -> CoreConfig {
        CoreConfig::load(CoreConfigOptions {
            cwd: Some(self.temp.path().join("project")),
            session_dir: None,
            path_env: PathEnv::from_map([
                ("HOME", self.temp.path().to_string_lossy()),
                (
                    "PI_CODING_AGENT_DIR",
                    self.temp.path().join("agent").to_string_lossy(),
                ),
            ]),
        })
        .expect("load config")
    }

    fn prompt_options() -> PromptRunOptions {
        PromptRunOptions {
            provider: None,
            mock: Some(CoreMockArg::OpenAiText),
            model: None,
            session_selection: SessionSelection::New,
            no_context_files: true,
            no_tools: true,
            no_builtin_tools: false,
            tool_allowlist: None,
            system_prompt: None,
            append_system_prompt: Vec::new(),
            thinking_level: ThinkingLevel::Medium,
        }
    }

    fn make_controller(&self) -> RuntimeController {
        let env = BTreeMap::<String, String>::new();
        let prepared = prepare_prompt_run(&self.config(), Self::prompt_options(), &env)
            .expect("prepare should succeed");
        RuntimeController::new(prepared.runtime)
    }

    fn make_runtime(&self) -> AgentRuntime<Box<dyn pi_ai_provider::ProviderClient>> {
        let env = BTreeMap::<String, String>::new();
        let prepared = prepare_prompt_run(&self.config(), Self::prompt_options(), &env)
            .expect("prepare should succeed");
        prepared.runtime
    }
}

#[tokio::test]
async fn submit_prompt_returns_before_runtime_finishes() {
    let fixture = CoreFixture::new();
    let mut controller = fixture.make_controller();

    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<RuntimeTaskMessage>();

    let submit_result = controller.submit_prompt("hello".to_owned(), tx);
    assert!(submit_result.is_ok(), "submit should succeed");

    // submit_prompt must have returned already (non-async); runtime task is still pending
    assert!(
        controller.is_running(),
        "controller should be running after submit"
    );

    // Drain messages until Finished arrives; assert it arrives within timeout
    let finished = tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            match rx.recv().await {
                Some(RuntimeTaskMessage::Finished { .. }) => return true,
                Some(RuntimeTaskMessage::Event(_)) => {}
                Some(
                    RuntimeTaskMessage::CompactionFinished { .. }
                    | RuntimeTaskMessage::Crashed { .. },
                )
                | None => return false,
            }
        }
    })
    .await;

    assert!(
        finished.unwrap_or(false),
        "runtime task should complete within timeout"
    );
}

#[tokio::test]
async fn controller_rejects_concurrent_prompt() {
    let fixture = CoreFixture::new();
    let mut controller = fixture.make_controller();

    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel::<RuntimeTaskMessage>();

    controller
        .submit_prompt("first".to_owned(), tx.clone())
        .expect("first submit should succeed");

    let second = controller.submit_prompt("second".to_owned(), tx);
    assert!(
        matches!(second, Err(TuiError::BusyPrompt)),
        "second submit while running should return BusyPrompt, got: {second:?}"
    );
}

#[tokio::test]
async fn completion_restores_runtime_for_second_prompt() {
    let fixture = CoreFixture::new();
    let mut controller = fixture.make_controller();

    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<RuntimeTaskMessage>();

    controller
        .submit_prompt("hello".to_owned(), tx.clone())
        .expect("first submit should succeed");

    // Drain until first Finished and restore runtime
    loop {
        match rx.recv().await.expect("channel should not close") {
            RuntimeTaskMessage::Finished { runtime, result } => {
                result.expect("first prompt should succeed");
                controller.finish(runtime);
                break;
            }
            RuntimeTaskMessage::Event(_)
            | RuntimeTaskMessage::CompactionFinished { .. }
            | RuntimeTaskMessage::Crashed { .. } => {}
        }
    }

    assert!(
        !controller.is_running(),
        "controller should be idle after finish"
    );

    // Submit second prompt
    controller
        .submit_prompt("second".to_owned(), tx)
        .expect("second submit after completion should succeed");

    assert!(
        controller.is_running(),
        "controller should be running on second prompt"
    );

    // Drain until second Finished
    let got_text = loop {
        match rx.recv().await.expect("channel should not close") {
            RuntimeTaskMessage::Finished { runtime, result } => {
                result.expect("second prompt should succeed");
                controller.finish(runtime);
                break false;
            }
            RuntimeTaskMessage::Event(RuntimeEvent::AssistantText { .. }) => break true,
            RuntimeTaskMessage::Event(_)
            | RuntimeTaskMessage::CompactionFinished { .. }
            | RuntimeTaskMessage::Crashed { .. } => {}
        }
    };

    // mock provider emits assistant text; ensure second prompt produced output
    assert!(got_text, "second prompt should emit assistant text");
}

/// Verifies that a sink returning `Err` causes `prompt_with_event_sink` to return
/// `RuntimeError::EventSink` — this is the lowest-level proof that the error is propagated
/// rather than silenced. The sink-failure-to-channel path is tested here directly on
/// `AgentRuntime` without going through `RuntimeController`.
#[tokio::test]
async fn sink_returning_err_yields_event_sink_runtime_error() {
    let fixture = CoreFixture::new();
    let mut runtime = fixture.make_runtime();

    let result = runtime
        .prompt_with_event_sink("hello".to_owned(), |_event| {
            Err(RuntimeError::EventSink {
                message: "channel closed".to_owned(),
            })
        })
        .await;

    assert!(
        matches!(result, Err(RuntimeError::EventSink { .. })),
        "a failing sink should surface as RuntimeError::EventSink, got: {result:?}"
    );
}

/// Verifies that a panicking prompt task causes `spawn_join_monitor` (the production
/// function used by `RuntimeController`) to send `Crashed` to the channel.
#[tokio::test]
async fn panicking_task_sends_crashed_message() {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<RuntimeTaskMessage>();

    let panicking_handle = tokio::spawn(async move {
        panic!("simulated task panic");
    });

    // Use the production function, not a hand-rolled copy.
    let _monitor = spawn_join_monitor(panicking_handle, tx);

    let crashed = tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            match rx.recv().await {
                Some(RuntimeTaskMessage::Crashed { message }) => return Some(message),
                Some(_) => {}
                None => return None,
            }
        }
    })
    .await
    .unwrap_or(None);

    assert!(
        crashed.is_some(),
        "Crashed message should be sent after task panic"
    );
    assert!(
        crashed.unwrap().contains("panic"),
        "Crashed message should describe the panic"
    );
}

/// Verifies that after a crash the controller transitions to Lost state and subsequent
/// `submit_prompt` calls return `RuntimeLost` rather than panicking.
#[tokio::test]
async fn crashed_controller_returns_runtime_lost_on_next_submit() {
    let fixture = CoreFixture::new();
    let mut controller = fixture.make_controller();

    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<RuntimeTaskMessage>();
    controller
        .submit_prompt("hello".to_owned(), tx.clone())
        .expect("first submit should succeed");

    // Simulate a crash by draining until Crashed (or Finished) and calling mark_crashed.
    // In practice, we trigger mark_crashed directly to test the state machine in isolation.
    // Drain and ignore the actual completion, then force the Lost state.
    tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            match rx.recv().await {
                Some(RuntimeTaskMessage::Finished { runtime, .. }) => {
                    controller.finish(runtime);
                    return;
                }
                Some(RuntimeTaskMessage::Crashed { message }) => {
                    controller.mark_crashed(message);
                    return;
                }
                Some(_) => {}
                None => return,
            }
        }
    })
    .await
    .expect("prompt should resolve");

    // Force Lost state explicitly (simulates a crash even if the mock succeeded above).
    controller.mark_crashed("simulated crash".to_owned());

    // Now submit_prompt must return RuntimeLost, not panic.
    let err = controller.submit_prompt("second".to_owned(), tx);
    assert!(
        matches!(err, Err(TuiError::RuntimeLost { .. })),
        "submit after crash should return RuntimeLost, got: {err:?}"
    );
}

/// Verifies that dropping `RuntimeController` while a prompt is running cancels the
/// actual prompt task. The provider's `stream()` future never returns and is outside
/// `AgentRuntime`'s cooperative abort select, so `RuntimeAbortHandle::abort()` alone
/// cannot finish it. The test only completes when `RuntimeController::drop()` calls the
/// stored tokio prompt abort handle and the pending provider future is dropped.
#[tokio::test]
async fn drop_while_running_cancels_prompt_task() {
    let provider = PendingProvider::default();
    let started = provider.started.clone();
    let dropped = provider.dropped.clone();
    let started_notification = started.notified();
    let (runtime, _temp) = pending_runtime(provider);
    let mut controller = RuntimeController::new(runtime);
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<RuntimeTaskMessage>();

    controller
        .submit_prompt("never finish".to_owned(), tx)
        .expect("submit should succeed");
    tokio::time::timeout(Duration::from_secs(2), started_notification)
        .await
        .expect("provider stream future should start");
    assert!(controller.is_running(), "controller should be running");

    let dropped_notification = dropped.notified();
    drop(controller);

    tokio::time::timeout(Duration::from_secs(2), dropped_notification)
        .await
        .expect("dropping controller should cancel and drop the provider future");

    let channel_closed = tokio::time::timeout(Duration::from_secs(2), rx.recv())
        .await
        .expect("runtime task sender should be dropped");
    assert!(
        channel_closed.is_none(),
        "drop should not emit a UI message"
    );
}

#[tokio::test]
async fn submit_compaction_returns_before_task_finishes_and_blocks_prompts() {
    let fixture = CoreFixture::new();
    let mut controller = fixture.make_controller();
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<RuntimeTaskMessage>();
    let started = Arc::new(Notify::new());
    let release = Arc::new(Notify::new());

    controller
        .start_compaction(tx.clone(), {
            let started = started.clone();
            let release = release.clone();
            move |runtime, _abort| async move {
                started.notify_waiters();
                release.notified().await;
                (runtime, Ok(None::<CoreCompactionResult>))
            }
        })
        .expect("compaction should start");

    tokio::time::timeout(Duration::from_secs(2), started.notified())
        .await
        .expect("compaction task should start");
    assert!(controller.is_running());

    let prompt_result = controller.submit_prompt("busy".to_owned(), tx);
    assert!(matches!(prompt_result, Err(TuiError::BusyPrompt)));

    release.notify_waiters();
    let runtime = tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            match rx.recv().await {
                Some(RuntimeTaskMessage::CompactionFinished { runtime, result }) => {
                    assert!(result.expect("compaction result should succeed").is_none());
                    return runtime;
                }
                Some(_) => {}
                None => panic!("compaction channel closed before finish"),
            }
        }
    })
    .await
    .expect("compaction should finish");
    controller.finish(runtime);

    assert!(!controller.is_running());
}

#[tokio::test]
async fn abort_while_compacting_restores_runtime_with_error() {
    let fixture = CoreFixture::new();
    let mut controller = fixture.make_controller();
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<RuntimeTaskMessage>();

    controller
        .start_compaction(tx.clone(), move |runtime, mut abort| async move {
            abort.cancelled().await;
            (runtime, Err(TuiError::CompactionAborted))
        })
        .expect("compaction should start");

    controller.abort();

    let runtime = tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            match rx.recv().await {
                Some(RuntimeTaskMessage::CompactionFinished { runtime, result }) => {
                    assert!(matches!(result, Err(TuiError::CompactionAborted)));
                    return runtime;
                }
                Some(_) => {}
                None => panic!("compaction channel closed before finish"),
            }
        }
    })
    .await
    .expect("aborted compaction should finish");
    controller.finish(runtime);

    controller
        .submit_prompt("after abort".to_owned(), tx)
        .expect("runtime should accept prompts after compaction abort");
}

fn pending_runtime(
    provider: PendingProvider,
) -> (AgentRuntime<Box<dyn ProviderClient>>, tempfile::TempDir) {
    let temp = tempfile::tempdir().expect("temp dir should be created");
    let path = temp.path().join("session.jsonl");
    let session = SessionStore::create(
        &path,
        session_header("pending-runtime", temp.path().to_string_lossy()),
    )
    .expect("session should be created");
    let provider: Box<dyn ProviderClient> = Box::new(provider);

    (
        AgentRuntime::new(provider, session, fake_model(), Vec::new()),
        temp,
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
        id: format!("session-tui-runtime-{id}"),
        timestamp: "2026-05-11T00:00:00.000Z".into(),
        cwd: cwd.into(),
        parent_session: None,
    }
}

#[derive(Debug, Clone, Default)]
struct PendingProvider {
    started: Arc<Notify>,
    dropped: Arc<Notify>,
}

#[async_trait]
impl ProviderClient for PendingProvider {
    async fn stream(
        &self,
        _request: ProviderRequest,
    ) -> Result<ProviderEventStream, ProviderError> {
        self.started.notify_waiters();
        let _drop_notify = DropNotify {
            dropped: self.dropped.clone(),
        };
        future::pending::<()>().await;
        unreachable!("pending provider never returns")
    }
}

struct DropNotify {
    dropped: Arc<Notify>,
}

impl Drop for DropNotify {
    fn drop(&mut self) {
        self.dropped.notify_waiters();
    }
}
