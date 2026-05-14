use pi_ai_types::{
    runtime::RuntimeEvent,
    stream::StopReason,
    tool::{ToolCall, ToolResult},
};
use pi_app_core::SessionTreeMode;
use pi_tui::{
    app::{AppCommand, PromptState, SelectorKind, TuiApp},
    auth_setup::{AuthProviderRow, AuthSetupMode, AuthSetupOverlay},
    keymap::TuiAction,
    transcript::{Transcript, TranscriptEntry},
    tree_view::TreeSelectorRow,
};

#[test]
fn starts_idle_with_empty_input() {
    let app = TuiApp::new("openai-text", "openai-text");

    assert_eq!(app.state(), PromptState::Idle);
    assert_eq!(app.input().text(), "");
    assert!(app.transcript().entries().is_empty());
}

#[test]
fn submit_action_moves_input_into_transcript_and_enters_running() {
    let mut app = TuiApp::new("openai-text", "openai-text");
    app.input_mut().insert("hello");

    let command = app.apply_action(TuiAction::SubmitPrompt);

    assert_eq!(
        command,
        Some(AppCommand::SubmitPrompt {
            prompt: "hello".to_owned(),
        })
    );
    assert_eq!(app.state(), PromptState::Running);
    assert_eq!(app.input().text(), "");
    assert_eq!(
        app.transcript().entries(),
        &[TranscriptEntry::User {
            text: "hello".to_owned(),
        }]
    );
}

#[test]
fn assistant_text_runtime_events_update_assistant_entry() {
    let mut app = running_app();

    app.apply_runtime_event(RuntimeEvent::AssistantText {
        text: "hel".to_owned(),
    });
    app.apply_runtime_event(RuntimeEvent::AssistantText {
        text: "lo".to_owned(),
    });

    assert_eq!(
        app.transcript().entries().last(),
        Some(&TranscriptEntry::Assistant {
            text: "hello".to_owned(),
        })
    );
}

#[test]
fn tool_call_and_tool_result_events_add_transcript_entries() {
    let mut app = running_app();

    app.apply_runtime_event(RuntimeEvent::ToolCall {
        call: ToolCall {
            id: "call-1".to_owned(),
            name: "read".to_owned(),
            arguments: serde_json::Map::new(),
            thought_signature: None,
        },
    });
    app.apply_runtime_event(RuntimeEvent::ToolResult {
        result: ToolResult {
            call_id: "call-1".to_owned(),
            name: "read".to_owned(),
            success: true,
            content: "file text".to_owned(),
        },
    });

    assert!(
        app.transcript()
            .entries()
            .contains(&TranscriptEntry::ToolCall {
                id: "call-1".to_owned(),
                name: "read".to_owned(),
            })
    );
    assert!(
        app.transcript()
            .entries()
            .contains(&TranscriptEntry::ToolResult {
                id: "call-1".to_owned(),
                text: "file text".to_owned(),
            })
    );
}

#[test]
fn stop_event_returns_to_idle() {
    let mut app = running_app();

    app.apply_runtime_event(RuntimeEvent::Stop {
        reason: StopReason::Stop,
    });

    assert_eq!(app.state(), PromptState::Idle);
}

#[test]
fn runtime_error_records_error_state() {
    let mut app = running_app();

    app.fail_prompt("provider failed");

    assert_eq!(app.state(), PromptState::Error);
    assert_eq!(
        app.transcript().entries().last(),
        Some(&TranscriptEntry::Error {
            message: "provider failed".to_owned(),
        })
    );
}

#[test]
fn compaction_status_transitions_are_distinct_from_prompt_running() {
    let mut app = TuiApp::new("openai-text", "openai-text");

    app.begin_compaction();
    assert_eq!(app.state(), PromptState::Compacting);

    app.complete_compaction();
    assert_eq!(app.state(), PromptState::CompactionComplete);

    app.begin_compaction();
    app.fail_compaction("summary failed");
    assert_eq!(app.state(), PromptState::CompactionError);
    assert_eq!(
        app.transcript().entries().last(),
        Some(&TranscriptEntry::Error {
            message: "summary failed".to_owned(),
        })
    );
}

#[test]
fn abort_action_transitions_running_to_aborting() {
    let mut app = running_app();

    let command = app.apply_action(TuiAction::AbortPrompt);

    assert_eq!(command, Some(AppCommand::AbortPrompt));
    assert_eq!(app.state(), PromptState::Aborting);
}

#[test]
fn scroll_page_up_disables_follow_tail() {
    let mut app = TuiApp::new("openai-text", "openai-text");

    let _ = app.apply_action(TuiAction::ScrollTranscriptPageUp);

    assert!(!app.transcript_viewport().is_following_tail());
    assert!(app.transcript_viewport().scroll_offset_lines() > 0);
}

#[test]
fn scroll_page_down_to_bottom_reenables_follow_tail() {
    let mut app = TuiApp::new("openai-text", "openai-text");

    let _ = app.apply_action(TuiAction::ScrollTranscriptPageUp);
    let _ = app.apply_action(TuiAction::ScrollTranscriptPageDown);

    assert!(app.transcript_viewport().is_following_tail());
    assert_eq!(app.transcript_viewport().scroll_offset_lines(), 0);
}

#[test]
fn scroll_to_top_and_bottom_update_viewport_state() {
    let mut app = TuiApp::new("openai-text", "openai-text");

    let _ = app.apply_action(TuiAction::ScrollTranscriptToTop);
    assert!(!app.transcript_viewport().is_following_tail());

    let _ = app.apply_action(TuiAction::ScrollTranscriptToBottom);
    assert!(app.transcript_viewport().is_following_tail());
    assert_eq!(app.transcript_viewport().scroll_offset_lines(), 0);
}

#[test]
fn replace_transcript_resets_viewport_to_follow_tail() {
    let mut app = TuiApp::new("openai-text", "openai-text");
    let _ = app.apply_action(TuiAction::ScrollTranscriptPageUp);
    assert!(!app.transcript_viewport().is_following_tail());

    let mut transcript = Transcript::default();
    transcript.push(TranscriptEntry::Assistant {
        text: "selected session".to_owned(),
    });

    app.replace_transcript(transcript);

    assert!(app.transcript_viewport().is_following_tail());
    assert_eq!(app.transcript_viewport().scroll_offset_lines(), 0);
    assert_eq!(
        app.transcript().entries(),
        &[TranscriptEntry::Assistant {
            text: "selected session".to_owned(),
        }]
    );
}

#[test]
fn open_selector_actions_return_commands_without_opening_empty_overlay() {
    let mut app = TuiApp::new("openai-text", "openai-text");

    assert_eq!(
        app.apply_action(TuiAction::OpenSessionSelector),
        Some(AppCommand::OpenSessionSelector)
    );
    assert!(app.selector_overlay().is_none());

    assert_eq!(
        app.apply_action(TuiAction::OpenModelSelector),
        Some(AppCommand::OpenModelSelector)
    );
    assert!(app.selector_overlay().is_none());
}

#[test]
fn opening_tree_selector_stores_switch_mode() {
    let mut app = TuiApp::new("openai-text", "openai-text");

    app.open_tree_selector(SessionTreeMode::Switch, vec![tree_row("u1", "Prompt")]);

    let overlay = app
        .tree_selector_overlay()
        .expect("tree selector should open");
    assert_eq!(overlay.mode(), SessionTreeMode::Switch);
    assert_eq!(overlay.state().items()[0].entry_id(), "u1");
}

#[test]
fn opening_fork_tree_selector_stores_fork_mode() {
    let mut app = TuiApp::new("openai-text", "openai-text");

    app.open_tree_selector(SessionTreeMode::Fork, vec![tree_row("a1", "Answer")]);

    assert_eq!(
        app.tree_selector_overlay()
            .expect("tree selector should open")
            .mode(),
        SessionTreeMode::Fork
    );
}

#[test]
fn confirming_tree_selector_returns_switch_or_fork_command() {
    let mut app = TuiApp::new("openai-text", "openai-text");
    app.open_tree_selector(SessionTreeMode::Switch, vec![tree_row("u1", "Prompt")]);

    assert_eq!(
        app.apply_action(TuiAction::SelectorConfirm),
        Some(AppCommand::SwitchTreeEntry {
            entry_id: "u1".to_owned(),
        })
    );
    assert!(app.tree_selector_overlay().is_none());

    app.open_tree_selector(SessionTreeMode::Fork, vec![tree_row("a1", "Answer")]);
    assert_eq!(
        app.apply_action(TuiAction::SelectorConfirm),
        Some(AppCommand::ForkFromTreeEntry {
            entry_id: "a1".to_owned(),
        })
    );
}

#[test]
fn cancelling_tree_selector_leaves_prompt_input_unchanged() {
    let mut app = TuiApp::new("openai-text", "openai-text");
    app.input_mut().insert("draft prompt");
    app.open_tree_selector(SessionTreeMode::Switch, vec![tree_row("u1", "Prompt")]);

    let command = app.apply_action(TuiAction::SelectorCancel);

    assert_eq!(
        command,
        Some(AppCommand::CancelTreeSelector {
            mode: SessionTreeMode::Switch,
        })
    );
    assert_eq!(app.input().text(), "draft prompt");
    assert!(app.tree_selector_overlay().is_none());
}

#[test]
fn open_login_action_returns_command_without_opening_overlay() {
    let mut app = TuiApp::new("openai", "gpt-5");

    assert_eq!(
        app.apply_action(TuiAction::OpenLogin),
        Some(AppCommand::OpenLogin)
    );
    assert!(app.auth_setup_overlay().is_none());
    assert!(app.selector_overlay().is_none());
}

#[test]
fn open_logout_action_returns_command_without_opening_overlay() {
    let mut app = TuiApp::new("openai", "gpt-5");

    assert_eq!(
        app.apply_action(TuiAction::OpenLogout),
        Some(AppCommand::OpenLogout)
    );
    assert!(app.auth_setup_overlay().is_none());
    assert!(app.selector_overlay().is_none());
}

#[test]
fn opening_api_key_entry_uses_auth_overlay_not_prompt_input() {
    let mut app = TuiApp::new("openai", "gpt-5");
    app.input_mut().insert("draft prompt");

    app.open_api_key_entry("openai", "OpenAI");
    app.push_auth_secret_char('s');
    app.push_auth_secret_char('k');

    assert_eq!(app.input().text(), "draft prompt");
    assert!(app.selector_overlay().is_none());
    let overlay = app.auth_setup_overlay().expect("auth overlay should open");
    assert!(matches!(overlay.mode(), AuthSetupMode::ApiKeyEntry { .. }));
    assert_eq!(overlay.secret_input().expect("secret input").masked(), "**");
}

#[test]
fn auth_cancel_restores_no_overlay_and_leaves_prompt_input_unchanged() {
    let mut app = TuiApp::new("openai", "gpt-5");
    app.input_mut().insert("draft prompt");
    app.open_api_key_entry("openai", "OpenAI");
    app.push_auth_secret_char('s');

    let command = app.apply_action(TuiAction::AuthCancel);

    assert_eq!(command, Some(AppCommand::CancelAuthSetup));
    assert!(app.auth_setup_overlay().is_none());
    assert_eq!(app.input().text(), "draft prompt");
}

#[test]
fn submit_api_key_command_emits_secret_and_keeps_overlay_open() {
    let mut app = TuiApp::new("openai", "gpt-5");
    let sentinel = "sk-phase5d-sentinel-secret";
    app.input_mut().insert("draft prompt");
    app.open_api_key_entry("openai", "OpenAI");
    for character in sentinel.chars() {
        app.push_auth_secret_char(character);
    }

    let command = app.apply_action(TuiAction::AuthSubmit);

    assert_eq!(
        command,
        Some(AppCommand::SubmitApiKey {
            provider_id: "openai".to_owned(),
            api_key: sentinel.to_owned(),
        })
    );
    assert!(matches!(
        app.auth_setup_overlay().map(AuthSetupOverlay::mode),
        Some(AuthSetupMode::ApiKeyEntry { .. })
    ));
    assert_eq!(app.input().text(), "draft prompt");
}

#[test]
fn empty_api_key_submit_keeps_overlay_open() {
    let mut app = TuiApp::new("openai", "gpt-5");
    app.open_api_key_entry("openai", "OpenAI");
    app.push_auth_secret_char(' ');

    let command = app.apply_action(TuiAction::AuthSubmit);

    assert!(command.is_none());
    assert!(app.auth_setup_overlay().is_some());
}

#[test]
fn auth_provider_confirm_returns_login_provider_command() {
    let mut app = TuiApp::new("openai", "gpt-5");
    app.open_login_selector(vec![AuthProviderRow::new(
        "openai",
        "OpenAI",
        "unconfigured",
        "3 models",
    )]);

    let command = app.apply_action(TuiAction::SelectorConfirm);

    assert_eq!(
        command,
        Some(AppCommand::ConfirmLoginProvider {
            provider_id: "openai".to_owned(),
        })
    );
    assert!(app.auth_setup_overlay().is_some());
}

#[test]
fn logout_provider_confirm_returns_logout_provider_command() {
    let mut app = TuiApp::new("openai", "gpt-5");
    app.open_logout_selector(vec![AuthProviderRow::new(
        "openai",
        "OpenAI",
        "configured",
        "stored key",
    )]);

    let command = app.apply_action(TuiAction::SelectorConfirm);

    assert_eq!(
        command,
        Some(AppCommand::ConfirmLogoutProvider {
            provider_id: "openai".to_owned(),
        })
    );
    assert!(app.auth_setup_overlay().is_some());
}

#[test]
fn submit_api_key_command_debug_is_redacted() {
    let command = AppCommand::SubmitApiKey {
        provider_id: "openai".to_owned(),
        api_key: "sk-phase5d-sentinel-secret".to_owned(),
    };

    let debug = format!("{command:?}");

    assert!(!debug.contains("sk-phase5d-sentinel-secret"));
    assert!(debug.contains("<redacted>"));
}

#[test]
fn confirm_selector_returns_selected_value_and_closes_overlay() {
    let mut app = TuiApp::new("openai-text", "openai-text");
    app.open_session_selector(vec!["first".to_owned(), "second".to_owned()]);
    let _ = app.apply_action(TuiAction::SelectorMoveDown);

    let command = app.apply_action(TuiAction::SelectorConfirm);

    assert_eq!(
        command,
        Some(AppCommand::ConfirmSelector {
            kind: SelectorKind::Session,
            value: "second".to_owned(),
        })
    );
    assert!(app.selector_overlay().is_none());
}

#[test]
fn cancel_selector_returns_command_and_closes_overlay() {
    let mut app = TuiApp::new("openai-text", "openai-text");
    app.open_model_selector(vec!["small".to_owned()]);

    let command = app.apply_action(TuiAction::SelectorCancel);

    assert_eq!(
        command,
        Some(AppCommand::CancelSelector {
            kind: SelectorKind::Model,
        })
    );
    assert!(app.selector_overlay().is_none());
}

fn running_app() -> TuiApp {
    let mut app = TuiApp::new("openai-text", "openai-text");
    app.input_mut().insert("hello");
    let _ = app.apply_action(TuiAction::SubmitPrompt);
    app
}

fn tree_row(entry_id: &str, label: &str) -> TreeSelectorRow {
    TreeSelectorRow::new(entry_id, label, "message", 0, true)
}
