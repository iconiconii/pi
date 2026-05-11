use std::{cell::RefCell, collections::BTreeMap, fs, io, rc::Rc};

use pi_ai_types::{model::ThinkingLevel, runtime::RuntimeEvent, stream::StopReason};
use pi_app_config::PathEnv;
use pi_app_core::{CoreConfig, CoreConfigOptions, CoreMockArg, PromptRunOptions, SessionSelection};
use pi_tui::{
    app::{PromptState, TuiApp},
    error::TuiError,
    event_loop::{EventLoop, TuiCoreOptions, TuiEvent, TuiRuntimeDriver, TuiSession},
    keymap::TuiAction,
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

#[tokio::test]
async fn real_runtime_mock_provider_reuses_session_for_two_prompts() {
    let fixture = CoreFixture::new();
    let config = fixture.config();
    let mut session = TuiSession::start(
        TuiCoreOptions {
            config,
            prompt_options: CoreFixture::prompt_options(),
        },
        &BTreeMap::<String, String>::new(),
    )
    .expect("session should start");

    session
        .submit_prompt("hello".to_owned())
        .await
        .expect("first prompt should run");
    session
        .submit_prompt("second".to_owned())
        .await
        .expect("second prompt should run");

    assert_eq!(session.app().state(), PromptState::Idle);
    assert!(
        session
            .app()
            .transcript()
            .entries()
            .contains(&TranscriptEntry::Assistant {
                text: "hello".to_owned(),
            },)
    );
    assert!(
        session
            .app()
            .transcript()
            .entries()
            .contains(&TranscriptEntry::Assistant {
                text: "second".to_owned(),
            },)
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

#[derive(Clone, Default)]
struct FakeLifecycle {
    events: Rc<RefCell<Vec<&'static str>>>,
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
}
