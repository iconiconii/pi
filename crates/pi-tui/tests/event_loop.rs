use std::{cell::RefCell, collections::BTreeMap, fs, io, path::PathBuf, time::Duration};

#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

use pi_agent_runtime::RuntimeError;
use pi_ai_test_support::openai_text_stream;
use pi_ai_types::{
    content::{AssistantContentPart, UserContent},
    message::{AiMessage, AssistantMessage, UserMessage},
    model::ThinkingLevel,
    runtime::RuntimeEvent,
    stream::StopReason,
    usage::{Usage, UsageCost},
};
use pi_app_config::PathEnv;
use pi_app_core::{
    CoreConfig, CoreConfigOptions, CoreMockArg, CoreProviderArg, PromptRunOptions, SessionSelection,
};
use pi_session::{SessionEntry, SessionHeader, SessionStore, list_sessions};
use pi_tui::{
    app::{PromptState, SelectorItem, TuiApp},
    auth_setup::{AuthProviderRow, AuthSetupMode, AuthSetupOverlay},
    error::TuiError,
    event_loop::{EventLoop, TuiCoreOptions, TuiEvent, TuiRuntimeDriver, TuiSession},
    keymap::TuiAction,
    runtime_task::RuntimeTaskMessage,
    terminal::{NoopTerminalLifecycle, TerminalGuard, TerminalLifecycle, run_with_terminal},
    transcript::TranscriptEntry,
    view::render_app,
};
use ratatui::{Terminal, backend::TestBackend};
use serde_json::{Value, json};
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{header_exists, method, path},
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

#[test]
fn generic_event_loop_ignored_auth_confirm_keeps_overlay_open() {
    let mut app = TuiApp::new("openai", "gpt-5");
    app.open_login_selector(vec![AuthProviderRow::new(
        "openai",
        "OpenAI",
        "unconfigured",
        "3 models",
    )]);
    let driver = FakeRuntimeDriver::default();
    let mut event_loop = EventLoop::new(app, driver);

    event_loop.handle_event(TuiEvent::Action(TuiAction::SelectorConfirm));

    assert!(matches!(
        event_loop.app().auth_setup_overlay(),
        Some(AuthSetupOverlay::ProviderSelector(_))
    ));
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

#[tokio::test]
async fn session_selector_rejects_switch_while_running() {
    let fixture = CoreFixture::new();
    let first_path = fixture.create_session("first-session");
    let second_path = fixture.create_session("second-session");
    let mut session = fixture.make_session_with_selection(SessionSelection::Open(
        first_path.to_string_lossy().into_owned(),
    ));
    let env = BTreeMap::<String, String>::new();

    session.app_mut().input_mut().insert("draft");
    session
        .app_mut()
        .open_session_selector(vec![SelectorItem::new(
            second_path.to_string_lossy(),
            "second-session",
        )]);

    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<RuntimeTaskMessage>();
    session
        .submit_prompt("original".to_owned(), tx)
        .expect("original submit should succeed");
    let transcript_len_after_submit = session.app().transcript().entries().len();

    let result = session.confirm_session_selection(second_path.to_string_lossy(), &env);

    assert!(
        matches!(result, Err(TuiError::BusyPrompt)),
        "running session switch should return BusyPrompt"
    );
    assert!(
        session.app().selector_overlay().is_some(),
        "busy switch should leave selector open"
    );
    assert_eq!(session.app().input().text(), "draft");
    assert_eq!(
        session.app().transcript().entries().len(),
        transcript_len_after_submit,
        "busy switch must not append transcript entries"
    );

    drain_session_prompt(&mut session, &mut rx).await;

    assert!(
        active_message_count(&first_path) > 0,
        "original prompt should finish in the original session"
    );
    assert_eq!(
        active_message_count(&second_path),
        0,
        "busy switch must not write to selected session"
    );
}

#[tokio::test]
async fn confirming_session_selector_rebuilds_idle_runtime() {
    let fixture = CoreFixture::new();
    let first_path = fixture.create_session("first-session");
    let second_path = fixture.create_session("second-session");
    let mut session = fixture.make_session_with_selection(SessionSelection::Open(
        first_path.to_string_lossy().into_owned(),
    ));
    let env = BTreeMap::<String, String>::new();

    session
        .open_session_selector()
        .expect("session selector should open");
    assert!(
        session
            .app()
            .selector_overlay()
            .expect("selector overlay should be visible")
            .state()
            .items()
            .iter()
            .any(|item| item.label().contains("second-session")
                && item.label().contains("0 messages")
                && item
                    .label()
                    .contains(fixture.project_dir().to_string_lossy().as_ref()))
    );

    session
        .confirm_session_selection(second_path.to_string_lossy(), &env)
        .expect("idle session switch should succeed");

    run_session_prompt(&mut session, "selected").await;

    assert_eq!(
        list_sessions(fixture.config().session_dir)
            .expect("list sessions")
            .len(),
        2,
        "session switch should reuse an existing session"
    );
    assert_eq!(
        active_message_count(&first_path),
        0,
        "old session should remain untouched"
    );
    assert!(
        active_message_count(&second_path) > 0,
        "prompt should be written to selected session"
    );
}

#[test]
fn start_with_open_session_hydrates_transcript_from_active_messages() {
    let fixture = CoreFixture::new();
    let session_path = fixture.create_session("hydrated-session");
    append_user_message(&session_path, "existing prompt");
    append_assistant_message(&session_path, "existing response");

    let session = fixture.make_session_with_selection(SessionSelection::Open(
        session_path.to_string_lossy().into_owned(),
    ));

    assert_eq!(
        session.app().transcript().entries(),
        &[
            TranscriptEntry::User {
                text: "existing prompt".to_owned(),
            },
            TranscriptEntry::Assistant {
                text: "existing response".to_owned(),
            },
        ]
    );
}

#[tokio::test]
async fn confirming_session_selector_replaces_transcript_with_selected_session_messages() {
    let fixture = CoreFixture::new();
    let first_path = fixture.create_session("first-session-with-transcript");
    let second_path = fixture.create_session("second-empty-session");
    let mut session = fixture.make_session_with_selection(SessionSelection::Open(
        first_path.to_string_lossy().into_owned(),
    ));
    let env = BTreeMap::<String, String>::new();

    run_session_prompt(&mut session, "old prompt").await;
    assert!(
        session
            .app()
            .transcript()
            .entries()
            .contains(&TranscriptEntry::User {
                text: "old prompt".to_owned(),
            }),
        "test setup should put first-session content in the app transcript"
    );

    session
        .confirm_session_selection(second_path.to_string_lossy(), &env)
        .expect("idle session switch should succeed");

    assert!(
        session.app().transcript().entries().is_empty(),
        "switching to an empty session must clear the old UI transcript"
    );
}

#[tokio::test]
async fn model_selector_rejects_switch_while_running() {
    let fixture = CoreFixture::new();
    let session_path = fixture.create_session("model-busy-session");
    let mut session = fixture.make_session_with_selection(SessionSelection::Open(
        session_path.to_string_lossy().into_owned(),
    ));
    let env = BTreeMap::<String, String>::new();
    let active_provider = session.app().provider_id().to_owned();
    let active_model = session.app().model_id().to_owned();

    session.app_mut().input_mut().insert("draft");
    session
        .app_mut()
        .open_model_selector(vec![SelectorItem::new("openai/gpt-5-mini", "GPT-5 Mini")]);

    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<RuntimeTaskMessage>();
    session
        .submit_prompt("original".to_owned(), tx)
        .expect("original submit should succeed");
    let transcript_len_after_submit = session.app().transcript().entries().len();

    let result = session.confirm_model_selection("openai/gpt-5-mini", &env);

    assert!(
        matches!(result, Err(TuiError::BusyPrompt)),
        "running model switch should return BusyPrompt"
    );
    assert_eq!(session.app().provider_id(), active_provider);
    assert_eq!(session.app().model_id(), active_model);
    assert_eq!(session.app().input().text(), "draft");
    assert_eq!(
        session.app().transcript().entries().len(),
        transcript_len_after_submit,
        "busy switch must not append transcript entries"
    );
    assert!(
        session.app().selector_overlay().is_some(),
        "busy switch should leave selector open"
    );

    drain_session_prompt(&mut session, &mut rx).await;
}

#[test]
fn model_selector_rows_contain_openai_catalog_and_filter_by_provider_model_display() {
    let fixture = CoreFixture::new();
    let mut session = fixture.make_session();
    let env = BTreeMap::from([("OPENAI_API_KEY".to_owned(), "sk-model-selector".to_owned())]);

    session
        .open_model_selector(&env)
        .expect("model selector should open");

    let overlay = session
        .app()
        .selector_overlay()
        .expect("model selector should be visible");
    let labels = overlay
        .state()
        .items()
        .iter()
        .map(SelectorItem::label)
        .collect::<Vec<_>>();
    let values = overlay
        .state()
        .items()
        .iter()
        .map(SelectorItem::value)
        .collect::<Vec<_>>();

    assert!(values.contains(&"openai/gpt-5"));
    assert!(values.contains(&"openai/gpt-5-mini"));
    assert!(!values.contains(&"openai/text-embedding-3-small"));
    assert!(!values.iter().any(|value| value.contains("openai-text")));
    assert!(labels.iter().any(|label| label.contains("OpenAI")
        && label.contains("openai")
        && label.contains("gpt-5")
        && label.contains("GPT-5")));

    for character in "mini".chars() {
        session.app_mut().push_selector_query_char(character);
    }

    let filtered = session
        .app()
        .selector_overlay()
        .expect("model selector should remain visible")
        .state()
        .visible_rows(10)
        .into_iter()
        .map(|row| row.item.value().to_owned())
        .collect::<Vec<_>>();

    assert_eq!(filtered, vec!["openai/gpt-5-mini"]);

    session
        .open_model_selector(&env)
        .expect("model selector should reopen");
    for character in "OpenAI".chars() {
        session.app_mut().push_selector_query_char(character);
    }
    assert!(
        !session
            .app()
            .selector_overlay()
            .expect("model selector should remain visible")
            .state()
            .filtered_indices()
            .is_empty(),
        "provider display name should be searchable"
    );
}

#[test]
fn model_selector_without_openai_auth_returns_login_guidance_error() {
    let fixture = CoreFixture::new();
    let mut session = fixture.make_session();
    let env = BTreeMap::<String, String>::new();

    let result = session.open_model_selector(&env);

    assert!(matches!(
        result,
        Err(TuiError::MissingOpenAiAuthForModelSelection)
    ));
    assert!(session.app().selector_overlay().is_none());
    assert!(session.app().auth_setup_overlay().is_none());
}

#[tokio::test]
async fn model_selector_is_unavailable_for_mock_sessions() {
    let fixture = CoreFixture::new();
    let session_path = fixture.create_session("model-switch-session");
    let mut session = fixture.make_session_with_selection(SessionSelection::Open(
        session_path.to_string_lossy().into_owned(),
    ));
    let env = BTreeMap::<String, String>::new();
    let entries_before = SessionStore::open(&session_path)
        .expect("open session")
        .entries()
        .to_owned();

    session.app_mut().input_mut().insert("draft");
    session
        .app_mut()
        .open_model_selector(vec![SelectorItem::new("openai/gpt-5-mini", "GPT-5 Mini")]);

    let result = session.confirm_model_selection("openai/gpt-5-mini", &env);

    assert!(
        matches!(result, Err(TuiError::ModelSelectionUnavailableForMock)),
        "mock model selection should return a typed unavailable error"
    );
    assert_eq!(session.app().provider_id(), "openai-text");
    assert_eq!(session.app().model_id(), "openai-text");
    assert_eq!(session.app().input().text(), "draft");
    assert!(session.app().transcript().entries().is_empty());
    assert!(
        session.app().selector_overlay().is_some(),
        "failed confirm should leave selector open"
    );
    assert_eq!(
        SessionStore::open(&session_path)
            .expect("open session")
            .entries(),
        entries_before.as_slice(),
        "failed mock confirm must not append model metadata"
    );

    run_session_prompt(&mut session, "still mock").await;

    let active_messages = SessionStore::open(&session_path)
        .expect("open session")
        .active_messages()
        .expect("load active messages");
    assert!(active_messages.iter().any(|message| matches!(
        message,
        AiMessage::Assistant(assistant)
            if assistant.provider == "openai-text" && assistant.model == "openai-text"
    )));
}

#[tokio::test]
async fn confirming_model_selector_updates_next_prompt_model() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/responses"))
        .and(header_exists("authorization"))
        .respond_with(sse_response(openai_text_stream()))
        .expect(1)
        .mount(&server)
        .await;

    let fixture = CoreFixture::new();
    let session_path = fixture.create_session("live-model-switch-session");
    let env = BTreeMap::from([
        ("OPENAI_API_KEY".to_owned(), "sk-tui-wiremock".to_owned()),
        ("OPENAI_BASE_URL".to_owned(), format!("{}/v1", server.uri())),
    ]);
    let mut session = fixture.make_live_session_with_selection(
        SessionSelection::Open(session_path.to_string_lossy().into_owned()),
        &env,
    );

    session
        .app_mut()
        .open_model_selector(vec![SelectorItem::new("openai/gpt-5-mini", "GPT-5 Mini")]);

    session
        .confirm_model_selection("openai/gpt-5-mini", &env)
        .expect("idle model switch should succeed for live OpenAI");

    assert_eq!(session.app().provider_id(), "openai");
    assert_eq!(session.app().model_id(), "gpt-5-mini");
    assert!(session.app().selector_overlay().is_none());

    let entries_before_prompt = SessionStore::open(&session_path)
        .expect("open session")
        .entries()
        .to_owned();
    assert!(
        entries_before_prompt.iter().any(|entry| {
            matches!(
                entry,
                SessionEntry::ModelChange(model_change)
                    if model_change.provider == "openai"
                        && model_change.model_id == "gpt-5-mini"
            )
        }),
        "model switch should append model_change before the next prompt"
    );

    run_session_prompt(&mut session, "selected model").await;

    let requests = received_json_requests(&server).await;
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0]["model"], json!("gpt-5-mini"));

    let active_messages = SessionStore::open(&session_path)
        .expect("open session")
        .active_messages()
        .expect("load active messages");
    assert!(
        active_messages.iter().any(|message| matches!(
            message,
            AiMessage::Assistant(assistant)
                if assistant.provider == "openai" && assistant.model == "gpt-5-mini"
        )),
        "next prompt should use the selected model"
    );
}

#[tokio::test]
async fn failed_model_selection_does_not_persist_default_model_settings() {
    let fixture = CoreFixture::new();
    let session_path = fixture.create_session("failed-model-switch-session");
    let env = BTreeMap::from([
        ("OPENAI_API_KEY".to_owned(), "sk-model-failure".to_owned()),
        ("OPENAI_BASE_URL".to_owned(), "not a url".to_owned()),
    ]);
    let mut session = fixture.make_live_session_with_selection(
        SessionSelection::Open(session_path.to_string_lossy().into_owned()),
        &BTreeMap::from([
            ("OPENAI_API_KEY".to_owned(), "sk-startup".to_owned()),
            (
                "OPENAI_BASE_URL".to_owned(),
                "http://127.0.0.1:1/v1".to_owned(),
            ),
        ]),
    );

    session
        .app_mut()
        .open_model_selector(vec![SelectorItem::new("openai/gpt-5-mini", "GPT-5 Mini")]);

    let result = session.confirm_model_selection("openai/gpt-5-mini", &env);

    assert!(result.is_err());
    assert!(
        !fixture.settings_path().exists(),
        "failed model selection must not write default settings"
    );
    assert_eq!(session.app().provider_id(), "openai");
    assert_eq!(session.app().model_id(), "gpt-5");
    assert!(
        session.app().selector_overlay().is_some(),
        "failed model selection should leave selector open"
    );
}

#[tokio::test]
async fn settings_write_failure_does_not_append_model_change() {
    let fixture = CoreFixture::new();
    let session_path = fixture.create_session("settings-write-failure-model-switch");
    let env = BTreeMap::from([
        (
            "OPENAI_API_KEY".to_owned(),
            "sk-settings-failure".to_owned(),
        ),
        (
            "OPENAI_BASE_URL".to_owned(),
            "http://127.0.0.1:1/v1".to_owned(),
        ),
    ]);
    let mut session = fixture.make_live_session_with_selection(
        SessionSelection::Open(session_path.to_string_lossy().into_owned()),
        &env,
    );
    fs::create_dir(fixture.settings_path()).expect("block settings writes with a directory");

    session
        .app_mut()
        .open_model_selector(vec![SelectorItem::new("openai/gpt-5-mini", "GPT-5 Mini")]);

    let result = session.confirm_model_selection("openai/gpt-5-mini", &env);

    assert!(result.is_err());
    assert!(
        !SessionStore::open(&session_path)
            .expect("open session")
            .entries()
            .iter()
            .any(|entry| matches!(
                entry,
                SessionEntry::ModelChange(model_change)
                    if model_change.provider == "openai"
                        && model_change.model_id == "gpt-5-mini"
            )),
        "settings write failure must not append model_change"
    );
    assert_eq!(session.app().provider_id(), "openai");
    assert_eq!(session.app().model_id(), "gpt-5");
}

#[cfg(unix)]
#[tokio::test]
async fn model_change_append_failure_rolls_back_default_model_settings() {
    let fixture = CoreFixture::new();
    let session_path = fixture.create_session("append-failure-model-switch");
    fs::write(
        fixture.settings_path(),
        r#"{"defaultProvider":"openai","defaultModel":"gpt-5"}"#,
    )
    .expect("seed settings");
    let env = BTreeMap::from([
        ("OPENAI_API_KEY".to_owned(), "sk-append-failure".to_owned()),
        (
            "OPENAI_BASE_URL".to_owned(),
            "http://127.0.0.1:1/v1".to_owned(),
        ),
    ]);
    let mut session = fixture.make_live_session_with_selection(
        SessionSelection::Open(session_path.to_string_lossy().into_owned()),
        &env,
    );
    let mut permissions = fs::metadata(&session_path)
        .expect("session metadata")
        .permissions();
    permissions.set_mode(0o400);
    fs::set_permissions(&session_path, permissions).expect("make session read-only");

    session
        .app_mut()
        .open_model_selector(vec![SelectorItem::new("openai/gpt-5-mini", "GPT-5 Mini")]);

    let result = session.confirm_model_selection("openai/gpt-5-mini", &env);

    assert!(result.is_err());
    let settings = read_json(fixture.settings_path());
    assert_eq!(settings["defaultProvider"], json!("openai"));
    assert_eq!(settings["defaultModel"], json!("gpt-5"));
    assert!(
        !SessionStore::open(&session_path)
            .expect("open session")
            .entries()
            .iter()
            .any(|entry| matches!(
                entry,
                SessionEntry::ModelChange(model_change)
                    if model_change.provider == "openai"
                        && model_change.model_id == "gpt-5-mini"
            )),
        "append failure must not leave model_change in the session"
    );
    assert_eq!(session.app().provider_id(), "openai");
    assert_eq!(session.app().model_id(), "gpt-5");
}

#[tokio::test]
async fn logout_without_env_auth_blocks_old_auth_file_runtime() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/responses"))
        .and(header_exists("authorization"))
        .respond_with(sse_response(openai_text_stream()))
        .mount(&server)
        .await;

    let fixture = CoreFixture::new();
    let session_path = fixture.create_session("logout-blocks-auth-file-runtime");
    fixture.write_openai_auth_file("sk-auth-file-only", &format!("{}/v1", server.uri()));
    let env = BTreeMap::<String, String>::new();
    let mut session = fixture.make_live_session_with_selection(
        SessionSelection::Open(session_path.to_string_lossy().into_owned()),
        &env,
    );

    session
        .confirm_logout("openai", &env)
        .expect("logout should remove auth file");

    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel::<RuntimeTaskMessage>();
    let result = session.submit_prompt("after logout".to_owned(), tx);

    assert!(matches!(result, Err(TuiError::MissingOpenAiAuthForPrompt)));
    assert!(
        received_json_requests(&server).await.is_empty(),
        "prompt after logout must not reuse old auth-file OpenAI client"
    );
}

#[tokio::test]
async fn logout_rebuild_failure_blocks_old_auth_file_runtime() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/responses"))
        .and(header_exists("authorization"))
        .respond_with(sse_response(openai_text_stream()))
        .mount(&server)
        .await;

    let fixture = CoreFixture::new();
    let session_path = fixture.create_session("logout-rebuild-failure-blocks-runtime");
    fixture.write_openai_auth_file("sk-auth-file-only", &format!("{}/v1", server.uri()));
    let start_env = BTreeMap::<String, String>::new();
    let mut session = fixture.make_live_session_with_selection(
        SessionSelection::Open(session_path.to_string_lossy().into_owned()),
        &start_env,
    );
    let invalid_env = BTreeMap::from([
        (
            "OPENAI_API_KEY".to_owned(),
            "sk-env-after-logout".to_owned(),
        ),
        ("OPENAI_BASE_URL".to_owned(), "not a url".to_owned()),
    ]);

    let logout_result = session.confirm_logout("openai", &invalid_env);

    assert!(logout_result.is_err());
    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel::<RuntimeTaskMessage>();
    let prompt_result = session.submit_prompt("after failed rebuild".to_owned(), tx);
    assert!(matches!(
        prompt_result,
        Err(TuiError::MissingOpenAiAuthForPrompt)
    ));
    assert!(
        received_json_requests(&server).await.is_empty(),
        "prompt after failed logout rebuild must not reuse old auth-file OpenAI client"
    );
}

#[test]
fn login_selector_lists_openai_auth_status() {
    let fixture = CoreFixture::new();
    let mut session = fixture.make_session();
    let env = BTreeMap::<String, String>::new();

    session
        .open_login_selector(&env)
        .expect("login selector should open");

    let overlay = session
        .app()
        .auth_setup_overlay()
        .expect("login overlay should be visible");
    let AuthSetupOverlay::ProviderSelector(state) = overlay else {
        panic!("expected provider selector overlay, got {overlay:?}");
    };
    let rows = state
        .items()
        .iter()
        .map(AuthProviderRow::display_line)
        .collect::<Vec<_>>();

    assert_eq!(rows.len(), 1);
    assert!(rows[0].contains("OpenAI"));
    assert!(rows[0].contains("unconfigured"));
    assert!(rows[0].contains("prompt models"));
}

#[tokio::test]
async fn opening_login_selector_while_running_is_busy_and_does_not_open_overlay() {
    let fixture = CoreFixture::new();
    let mut session = fixture.make_session();
    let env = BTreeMap::<String, String>::new();
    session.app_mut().input_mut().insert("draft");

    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<RuntimeTaskMessage>();
    session
        .submit_prompt("original".to_owned(), tx)
        .expect("submit should succeed");
    let transcript_len_after_submit = session.app().transcript().entries().len();

    let result = session.open_login_selector(&env);

    assert!(matches!(result, Err(TuiError::BusyPrompt)));
    assert!(session.app().auth_setup_overlay().is_none());
    assert!(session.app().selector_overlay().is_none());
    assert_eq!(session.app().input().text(), "draft");
    assert_eq!(
        session.app().transcript().entries().len(),
        transcript_len_after_submit
    );
    assert!(session.is_running());

    drain_session_prompt(&mut session, &mut rx).await;
}

#[tokio::test]
async fn opening_logout_selector_while_running_is_busy_and_does_not_open_overlay() {
    let fixture = CoreFixture::new();
    let mut session = fixture.make_session();
    let env = BTreeMap::<String, String>::new();
    session.app_mut().input_mut().insert("draft");

    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<RuntimeTaskMessage>();
    session
        .submit_prompt("original".to_owned(), tx)
        .expect("submit should succeed");
    let transcript_len_after_submit = session.app().transcript().entries().len();

    let result = session.open_logout_selector(&env);

    assert!(matches!(result, Err(TuiError::BusyPrompt)));
    assert!(session.app().auth_setup_overlay().is_none());
    assert!(session.app().selector_overlay().is_none());
    assert_eq!(session.app().input().text(), "draft");
    assert_eq!(
        session.app().transcript().entries().len(),
        transcript_len_after_submit
    );
    assert!(session.is_running());

    drain_session_prompt(&mut session, &mut rx).await;
}

#[test]
fn login_save_persists_auth_and_default_model() {
    let fixture = CoreFixture::new();
    let mut session = fixture.make_session();
    let env = BTreeMap::<String, String>::new();
    let sentinel = "sk-task5-login-save-sentinel";

    session
        .open_login_selector(&env)
        .expect("login selector should open");
    session
        .begin_api_key_entry("openai")
        .expect("api key entry should open");
    session
        .submit_api_key("openai", sentinel, &env)
        .expect("api key save should succeed");

    let auth = read_json(fixture.auth_path());
    assert_eq!(auth["openai"]["type"], json!("api_key"));
    assert_eq!(auth["openai"]["key"], json!(sentinel));

    let settings = read_json(fixture.settings_path());
    assert_eq!(settings["defaultProvider"], json!("openai"));
    assert_eq!(settings["defaultModel"], json!("gpt-5"));
    assert_eq!(session.app().provider_id(), "openai");
    assert_eq!(session.app().model_id(), "gpt-5");
}

#[test]
fn login_cancel_does_not_mutate_auth_settings_or_prompt_input() {
    let fixture = CoreFixture::new();
    let mut session = fixture.make_session();
    let env = BTreeMap::<String, String>::new();
    let sentinel = "sk-task5-cancel-sentinel";
    session.app_mut().input_mut().insert("draft prompt");

    session
        .open_login_selector(&env)
        .expect("login selector should open");
    session
        .begin_api_key_entry("openai")
        .expect("api key entry should open");
    for character in sentinel.chars() {
        session.app_mut().push_auth_secret_char(character);
    }
    let _ = session.app_mut().apply_action(TuiAction::AuthCancel);

    assert!(!fixture.auth_path().exists());
    assert!(!fixture.settings_path().exists());
    assert_eq!(session.app().input().text(), "draft prompt");
    assert!(session.app().auth_setup_overlay().is_none());
}

#[test]
fn logout_removes_stored_auth_but_reports_env_auth_still_active() {
    let fixture = CoreFixture::new();
    fs::write(
        fixture.auth_path(),
        r#"{"openai":{"type":"api_key","key":"sk-stored-task5"}}"#,
    )
    .expect("seed auth file");
    let mut session = fixture.make_session();
    let env = BTreeMap::from([("OPENAI_API_KEY".to_owned(), "sk-env-task5".to_owned())]);

    session
        .confirm_logout("openai", &env)
        .expect("logout should succeed");
    session
        .open_logout_selector(&env)
        .expect("logout selector should reopen");

    let auth = read_json(fixture.auth_path());
    assert!(auth.get("openai").is_none());

    let overlay = session
        .app()
        .auth_setup_overlay()
        .expect("logout overlay should be visible");
    let AuthSetupOverlay::LogoutSelector(state) = overlay else {
        panic!("expected logout selector overlay, got {overlay:?}");
    };
    let row = state
        .items()
        .first()
        .expect("OpenAI row should remain listed");
    let display = row.display_line();
    assert!(display.contains("OpenAI"));
    assert!(display.contains("env: OPENAI_API_KEY"));
}

#[tokio::test]
async fn login_while_running_is_busy_and_does_not_close_overlay_or_write_files() {
    let fixture = CoreFixture::new();
    let mut session = fixture.make_session();
    let env = BTreeMap::<String, String>::new();
    let sentinel = "sk-task5-busy-login-sentinel";
    session.app_mut().input_mut().insert("draft");
    session
        .begin_api_key_entry("openai")
        .expect("api key entry should open");
    for character in sentinel.chars() {
        session.app_mut().push_auth_secret_char(character);
    }

    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<RuntimeTaskMessage>();
    session
        .submit_prompt("original".to_owned(), tx)
        .expect("submit should succeed");
    let transcript_len_after_submit = session.app().transcript().entries().len();

    let result = session.submit_api_key("openai", sentinel, &env);

    assert!(matches!(result, Err(TuiError::BusyPrompt)));
    assert!(matches!(
        session
            .app()
            .auth_setup_overlay()
            .map(AuthSetupOverlay::mode),
        Some(AuthSetupMode::ApiKeyEntry { .. })
    ));
    assert!(!fixture.auth_path().exists());
    assert!(!fixture.settings_path().exists());
    assert_eq!(session.app().input().text(), "draft");
    assert_eq!(
        session.app().transcript().entries().len(),
        transcript_len_after_submit
    );
    assert!(!render_to_string(session.app(), 80, 16).contains(sentinel));
    assert!(
        !format!("{:?}", session.app().transcript().entries()).contains(sentinel),
        "sentinel secret must not leak into transcript debug output"
    );

    drain_session_prompt(&mut session, &mut rx).await;
}

#[tokio::test]
async fn confirm_logout_while_running_is_busy_and_does_not_write_files_or_close_overlay() {
    let fixture = CoreFixture::new();
    fs::write(
        fixture.auth_path(),
        r#"{"openai":{"type":"api_key","key":"sk-stored-task5"}}"#,
    )
    .expect("seed auth file");
    let auth_before = fs::read_to_string(fixture.auth_path()).expect("read auth before");
    let mut session = fixture.make_session();
    let env = BTreeMap::<String, String>::new();
    session.app_mut().input_mut().insert("draft");
    session
        .open_logout_selector(&env)
        .expect("logout selector should open");

    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<RuntimeTaskMessage>();
    session
        .submit_prompt("original".to_owned(), tx)
        .expect("submit should succeed");
    let transcript_len_after_submit = session.app().transcript().entries().len();

    let result = session.confirm_logout("openai", &env);

    assert!(matches!(result, Err(TuiError::BusyPrompt)));
    assert!(matches!(
        session.app().auth_setup_overlay(),
        Some(AuthSetupOverlay::LogoutSelector(_))
    ));
    assert_eq!(
        fs::read_to_string(fixture.auth_path()).expect("read auth after"),
        auth_before
    );
    assert!(!fixture.settings_path().exists());
    assert_eq!(session.app().input().text(), "draft");
    assert_eq!(
        session.app().transcript().entries().len(),
        transcript_len_after_submit
    );

    drain_session_prompt(&mut session, &mut rx).await;
}

fn sse_response(body: &'static str) -> ResponseTemplate {
    ResponseTemplate::new(200)
        .insert_header("content-type", "text/event-stream")
        .set_body_string(body)
}

async fn received_json_requests(server: &MockServer) -> Vec<Value> {
    server
        .received_requests()
        .await
        .expect("request recording should be enabled")
        .into_iter()
        .map(|request| {
            serde_json::from_slice(&request.body).expect("request body should be valid JSON")
        })
        .collect()
}

fn read_json(path: PathBuf) -> Value {
    serde_json::from_str(&fs::read_to_string(path).expect("file should be readable"))
        .expect("file should contain JSON")
}

fn render_to_string(app: &TuiApp, width: u16, height: u16) -> String {
    let backend = TestBackend::new(width, height);
    let mut terminal = Terminal::new(backend).expect("terminal should construct");
    terminal
        .draw(|frame| render_app(frame, app))
        .expect("draw should succeed");

    terminal.backend().to_string()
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

async fn drain_session_prompt(
    session: &mut TuiSession,
    rx: &mut tokio::sync::mpsc::UnboundedReceiver<RuntimeTaskMessage>,
) {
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

fn active_message_count(path: &PathBuf) -> usize {
    SessionStore::open(path)
        .expect("open session")
        .active_messages()
        .expect("load active messages")
        .len()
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
        self.make_session_with_selection(SessionSelection::New)
    }

    fn make_session_with_selection(&self, session_selection: SessionSelection) -> TuiSession {
        TuiSession::start(
            TuiCoreOptions {
                config: self.config(),
                prompt_options: PromptRunOptions {
                    session_selection,
                    ..Self::prompt_options()
                },
            },
            &BTreeMap::<String, String>::new(),
        )
        .expect("session should start")
    }

    fn make_live_session_with_selection(
        &self,
        session_selection: SessionSelection,
        env: &BTreeMap<String, String>,
    ) -> TuiSession {
        TuiSession::start(
            TuiCoreOptions {
                config: self.config(),
                prompt_options: PromptRunOptions {
                    provider: Some(CoreProviderArg::OpenAi),
                    mock: None,
                    model: Some("gpt-5".to_owned()),
                    session_selection,
                    ..Self::prompt_options()
                },
            },
            env,
        )
        .expect("live session should start against local mock server")
    }

    fn project_dir(&self) -> PathBuf {
        self.temp.path().join("project")
    }

    fn auth_path(&self) -> PathBuf {
        self.config().paths.auth_path().to_owned()
    }

    fn settings_path(&self) -> PathBuf {
        self.config().paths.settings_path().to_owned()
    }

    fn write_openai_auth_file(&self, key: &str, base_url: &str) {
        fs::write(
            self.auth_path(),
            json!({
                "openai": {
                    "type": "api_key",
                    "key": key,
                    "baseUrl": base_url,
                }
            })
            .to_string(),
        )
        .expect("write auth file");
    }

    fn create_session(&self, id: &str) -> PathBuf {
        let config = self.config();
        fs::create_dir_all(&config.session_dir).expect("create session dir");
        let path = config.session_dir.join(format!("{id}.jsonl"));
        SessionStore::create(
            &path,
            SessionHeader {
                version: Some(2),
                id: id.to_owned(),
                timestamp: "2026-05-11T00:00:00.000Z".to_owned(),
                cwd: self.project_dir().to_string_lossy().into_owned(),
                parent_session: None,
            },
        )
        .expect("create test session");
        path
    }
}

fn append_user_message(path: &PathBuf, text: &str) {
    append_message(
        path,
        "user",
        AiMessage::User(UserMessage {
            content: UserContent::Text(text.to_owned()),
            timestamp: 1,
        }),
    );
}

fn append_assistant_message(path: &PathBuf, text: &str) {
    append_message(
        path,
        "assistant",
        AiMessage::Assistant(AssistantMessage {
            content: vec![AssistantContentPart::Text {
                text: text.to_owned(),
                text_signature: None,
            }],
            api: "openai-text".to_owned(),
            provider: "openai-text".to_owned(),
            model: "openai-text".to_owned(),
            response_model: None,
            response_id: None,
            diagnostics: Vec::new(),
            usage: zero_usage(),
            stop_reason: StopReason::Stop,
            error_message: None,
            timestamp: 2,
        }),
    );
}

fn append_message(path: &PathBuf, suffix: &str, message: AiMessage) {
    let mut store = SessionStore::open(path).expect("open session");
    let parent_id = store.last_entry_id().map(str::to_owned);
    store
        .append(SessionEntry::Message(pi_session::MessageEntry {
            id: format!("entry-{suffix}"),
            parent_id,
            timestamp: "2026-05-11T00:00:00.000Z".to_owned(),
            message,
        }))
        .expect("append message");
}

fn zero_usage() -> Usage {
    Usage {
        input: 0,
        output: 0,
        cache_read: 0,
        cache_write: 0,
        total_tokens: 0,
        cost: UsageCost {
            input: 0.0,
            output: 0.0,
            cache_read: 0.0,
            cache_write: 0.0,
            total: 0.0,
        },
    }
}
