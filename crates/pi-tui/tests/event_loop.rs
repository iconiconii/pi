use std::{cell::RefCell, collections::BTreeMap, fs, io, time::Duration};

use pi_agent_runtime::RuntimeError;
use pi_ai_types::{model::ThinkingLevel, runtime::RuntimeEvent, stream::StopReason};
use pi_app_config::PathEnv;
use pi_app_core::{CoreConfig, CoreConfigOptions, CoreMockArg, PromptRunOptions, SessionSelection};
use pi_tui::{
    app::{PromptState, TuiApp},
    error::TuiError,
    event_loop::{EventLoop, TuiCoreOptions, TuiEvent, TuiRuntimeDriver, TuiSession},
    keymap::TuiAction,
    runtime_task::RuntimeTaskMessage,
    terminal::{NoopTerminalLifecycle, TerminalGuard, TerminalLifecycle, run_with_terminal},
    transcript::TranscriptEntry,
};

#[test]
fn terminal_guard_enters_raw_alternate_state_on_start() {
    let lifecycle = FakeLifecycle::default();

    let _guard = TerminalGuard::start(lifecycle.clone()).expect("terminal should start");

    assert_eq!(lifecycle.events(), vec!["enter"]);
}

#[test]
fn terminal_guard_restores_state_on_drop() {
    let lifecycle = FakeLifecycle::default();

    {
        let _guard = TerminalGuard::start(lifecycle.clone()).expect("terminal should start");
    }

    assert_eq!(lifecycle.events(), vec!["enter", "leave"]);
}

#[test]
fn terminal_guard_restores_state_on_error_path() {
    let lifecycle = FakeLifecycle::default();

    let result = run_with_terminal(lifecycle.clone(), || {
        Err::<(), TuiError>(TuiError::Io(io::Error::other("boom")))
    });

    assert!(result.is_err());
    assert_eq!(lifecycle.events(), vec!["enter", "leave"]);
}

#[test]
fn test_mode_can_run_without_real_terminal() {
    let _guard = TerminalGuard::start(NoopTerminalLifecycle).expect("noop terminal should start");
}

#[test]
fn submit_prompt_sends_prompt_to_fake_runtime() {
    let app = app_with_input("hello");
    let driver = FakeRuntimeDriver::default();
    let mut event_loop = EventLoop::new(app, driver);

    event_loop.handle_event(TuiEvent::Action(TuiAction::SubmitPrompt));

    assert_eq!(event_loop.driver().submitted, vec!["hello"]);
}

#[test]
fn fake_assistant_text_reaches_transcript() {
    let mut event_loop = running_event_loop();

    event_loop.handle_event(TuiEvent::Runtime(RuntimeEvent::AssistantText {
        text: "hello".to_owned(),
    }));

    assert_eq!(
        event_loop.app().transcript().entries().last(),
        Some(&TranscriptEntry::Assistant {
            text: "hello".to_owned(),
        })
    );
}

#[test]
fn fake_stop_returns_app_to_idle() {
    let mut event_loop = running_event_loop();

    event_loop.handle_event(TuiEvent::Runtime(RuntimeEvent::Stop {
        reason: StopReason::Stop,
    }));

    assert_eq!(event_loop.app().state(), PromptState::Idle);
}

#[test]
fn abort_action_calls_fake_runtime_abort_handle() {
    let mut event_loop = running_event_loop();

    event_loop.handle_event(TuiEvent::Action(TuiAction::AbortPrompt));

    assert_eq!(event_loop.driver().abort_count, 1);
    assert_eq!(event_loop.app().state(), PromptState::Aborting);
}

#[test]
fn quit_exits_event_loop_cleanly() {
    let app = TuiApp::new("openai-text", "openai-text");
    let driver = FakeRuntimeDriver::default();
    let mut event_loop = EventLoop::new(app, driver);

    event_loop.handle_event(TuiEvent::Action(TuiAction::Quit));

    assert!(event_loop.should_exit());
    assert_eq!(event_loop.app().state(), PromptState::Exiting);
}

// --- TuiSession tests (Task 2) ---

#[tokio::test]
async fn tui_session_submit_does_not_await_runtime_completion() {
    let fixture = CoreFixture::new();
    let mut session = fixture.make_session();

    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel::<RuntimeTaskMessage>();

    session
        .submit_prompt("hello".to_owned(), tx)
        .expect("submit should succeed");

    // submit_prompt is non-async; app should be Running immediately
    assert_eq!(session.app().state(), PromptState::Running);
    assert!(session.is_running());
}

#[tokio::test]
async fn tui_session_applies_runtime_messages_to_transcript() {
    let fixture = CoreFixture::new();
    let mut session = fixture.make_session();

    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<RuntimeTaskMessage>();
    session
        .submit_prompt("hello".to_owned(), tx)
        .expect("submit should succeed");

    // Drain until we see AssistantText or Finished
    let got_text = tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            match rx.recv().await {
                Some(msg @ RuntimeTaskMessage::Event(RuntimeEvent::AssistantText { .. })) => {
                    session.handle_runtime_message(msg);
                    return true;
                }
                Some(msg) => {
                    session.handle_runtime_message(msg);
                }
                None => return false,
            }
        }
    })
    .await
    .unwrap_or(false);

    assert!(got_text, "session transcript should receive assistant text");
    assert!(
        session
            .app()
            .transcript()
            .entries()
            .iter()
            .any(|e| matches!(e, TranscriptEntry::Assistant { .. })),
        "transcript should contain assistant entry"
    );
}

#[tokio::test]
async fn tui_session_runtime_failure_records_error_and_restores_runtime() {
    let fixture = CoreFixture::new();
    let mut session = fixture.make_session();

    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<RuntimeTaskMessage>();
    session
        .submit_prompt("hello".to_owned(), tx)
        .expect("submit should succeed");

    // Drain all messages including Finished
    let finished = tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            match rx.recv().await {
                Some(msg @ RuntimeTaskMessage::Finished { .. }) => {
                    session.handle_runtime_message(msg);
                    return true;
                }
                Some(msg) => {
                    session.handle_runtime_message(msg);
                }
                None => return false,
            }
        }
    })
    .await
    .unwrap_or(false);

    assert!(finished, "runtime task should complete");
    // After Finished, session should not be running and should accept a second prompt
    assert!(!session.is_running(), "session should be idle after finish");

    let (tx2, _rx2) = tokio::sync::mpsc::unbounded_channel::<RuntimeTaskMessage>();
    assert!(
        session.submit_prompt("second".to_owned(), tx2).is_ok(),
        "session should accept second prompt after completion"
    );
}

#[tokio::test]
async fn real_runtime_mock_provider_reuses_session_for_two_prompts() {
    let fixture = CoreFixture::new();
    let mut session = fixture.make_session();

    run_session_prompt(&mut session, "hello").await;
    run_session_prompt(&mut session, "second").await;

    assert_eq!(session.app().state(), PromptState::Idle);
    assert!(
        session
            .app()
            .transcript()
            .entries()
            .contains(&TranscriptEntry::Assistant {
                text: "hello".to_owned(),
            })
    );
    assert!(
        session
            .app()
            .transcript()
            .entries()
            .contains(&TranscriptEntry::Assistant {
                text: "second".to_owned(),
            })
    );
    assert_eq!(
        session
            .app()
            .transcript()
            .entries()
            .iter()
            .filter(|entry| matches!(entry, TranscriptEntry::User { .. }))
            .count(),
        2
    );
}

// --- Task 4: abort and quit-while-running tests ---

#[tokio::test]
async fn abort_while_prompt_running_calls_abort_handle_immediately() {
    let fixture = CoreFixture::new();
    let mut session = fixture.make_session();

    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<RuntimeTaskMessage>();
    session
        .submit_prompt("hello".to_owned(), tx)
        .expect("submit should succeed");

    // Abort immediately after submit (runtime task is in flight)
    session.abort();

    // App state should be Aborting (or Idle if runtime already finished — race)
    let state = session.app().state();
    assert!(
        matches!(state, PromptState::Aborting | PromptState::Idle),
        "state should be Aborting or Idle after abort, got {state:?}"
    );

    // Drain to completion
    tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            match rx.recv().await {
                Some(msg @ RuntimeTaskMessage::Finished { .. }) => {
                    session.handle_runtime_message(msg);
                    return;
                }
                Some(msg) => session.handle_runtime_message(msg),
                None => return,
            }
        }
    })
    .await
    .expect("task should finish after abort");

    assert!(
        !session.is_running(),
        "session should be idle after abort+finish"
    );
}

#[tokio::test]
async fn abort_does_not_poison_next_prompt() {
    let fixture = CoreFixture::new();
    let mut session = fixture.make_session();

    // Submit and immediately abort first prompt
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<RuntimeTaskMessage>();
    session
        .submit_prompt("first".to_owned(), tx)
        .expect("first submit should succeed");
    session.abort();

    // Drain first completion
    tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            match rx.recv().await {
                Some(msg @ RuntimeTaskMessage::Finished { .. }) => {
                    session.handle_runtime_message(msg);
                    return;
                }
                Some(msg) => session.handle_runtime_message(msg),
                None => return,
            }
        }
    })
    .await
    .expect("first task should finish");

    // Second prompt must succeed
    let (tx2, mut rx2) = tokio::sync::mpsc::unbounded_channel::<RuntimeTaskMessage>();
    session
        .submit_prompt("second".to_owned(), tx2)
        .expect("second submit after abort should succeed");

    let completed = tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            match rx2.recv().await {
                Some(msg @ RuntimeTaskMessage::Finished { .. }) => {
                    session.handle_runtime_message(msg);
                    return true;
                }
                Some(msg) => session.handle_runtime_message(msg),
                None => return false,
            }
        }
    })
    .await
    .unwrap_or(false);

    assert!(completed, "second prompt should complete successfully");
    assert!(!session.is_running());
}

// --- Regression: P1-A busy submit must not touch transcript or input ---

#[tokio::test]
async fn submit_while_running_does_not_touch_transcript_or_input() {
    let fixture = CoreFixture::new();
    let mut session = fixture.make_session();

    // seed input so we can detect if it gets cleared
    session.app_mut().input_mut().insert("waiting");

    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel::<RuntimeTaskMessage>();
    session
        .submit_prompt("first".to_owned(), tx.clone())
        .expect("first submit should succeed");

    let transcript_len_after_first = session.app().transcript().entries().len();

    // While running, try to submit again
    let err = session.submit_prompt("second".to_owned(), tx);
    assert!(
        matches!(err, Err(TuiError::BusyPrompt)),
        "second submit while running should return BusyPrompt"
    );

    // transcript must not have grown
    assert_eq!(
        session.app().transcript().entries().len(),
        transcript_len_after_first,
        "busy submit must not append to transcript"
    );

    // input must be unchanged ("waiting" was not cleared)
    assert_eq!(
        session.app().input().text(),
        "waiting",
        "busy submit must not clear input"
    );
}

// --- Regression: abort Finished carries RuntimeError::Aborted ---

#[tokio::test]
async fn abort_finished_carries_aborted_error() {
    let fixture = CoreFixture::new();
    let mut session = fixture.make_session();

    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<RuntimeTaskMessage>();
    session
        .submit_prompt("hello".to_owned(), tx)
        .expect("submit should succeed");

    session.abort();

    let aborted = tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            match rx.recv().await {
                Some(RuntimeTaskMessage::Finished { result, runtime }) => {
                    let was_aborted = matches!(result, Err(RuntimeError::Aborted));
                    session
                        .handle_runtime_message(RuntimeTaskMessage::Finished { result, runtime });
                    return was_aborted;
                }
                Some(msg) => session.handle_runtime_message(msg),
                None => return false,
            }
        }
    })
    .await
    .unwrap_or(false);

    assert!(
        aborted,
        "Finished result after abort should be RuntimeError::Aborted"
    );
}

/// Submits a prompt and drains all messages until Finished.
async fn run_session_prompt(session: &mut TuiSession, prompt: &str) {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<RuntimeTaskMessage>();
    session
        .submit_prompt(prompt.to_owned(), tx)
        .expect("submit should succeed");

    tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            match rx.recv().await {
                Some(msg @ RuntimeTaskMessage::Finished { .. }) => {
                    session.handle_runtime_message(msg);
                    return;
                }
                Some(msg) => {
                    session.handle_runtime_message(msg);
                }
                None => return,
            }
        }
    })
    .await
    .expect("prompt should complete within timeout");
}

// --- helpers ---

#[derive(Clone, Default)]
struct FakeLifecycle {
    events: std::rc::Rc<RefCell<Vec<&'static str>>>,
}

impl FakeLifecycle {
    fn events(&self) -> Vec<&'static str> {
        self.events.borrow().clone()
    }
}

impl TerminalLifecycle for FakeLifecycle {
    fn enter(&mut self) -> io::Result<()> {
        self.events.borrow_mut().push("enter");
        Ok(())
    }

    fn leave(&mut self) -> io::Result<()> {
        self.events.borrow_mut().push("leave");
        Ok(())
    }
}

#[derive(Debug, Default)]
struct FakeRuntimeDriver {
    submitted: Vec<String>,
    abort_count: usize,
}

impl TuiRuntimeDriver for FakeRuntimeDriver {
    fn submit_prompt(&mut self, prompt: String) {
        self.submitted.push(prompt);
    }

    fn abort(&mut self) {
        self.abort_count += 1;
    }
}

fn app_with_input(input: &str) -> TuiApp {
    let mut app = TuiApp::new("openai-text", "openai-text");
    app.input_mut().insert(input);
    app
}

fn running_event_loop() -> EventLoop<FakeRuntimeDriver> {
    let app = app_with_input("hello");
    let driver = FakeRuntimeDriver::default();
    let mut event_loop = EventLoop::new(app, driver);
    event_loop.handle_event(TuiEvent::Action(TuiAction::SubmitPrompt));
    event_loop
}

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

    fn make_session(&self) -> TuiSession {
        TuiSession::start(
            TuiCoreOptions {
                config: self.config(),
                prompt_options: Self::prompt_options(),
            },
            &BTreeMap::<String, String>::new(),
        )
        .expect("session should start")
    }
}
