use pi_ai_types::{
    runtime::RuntimeEvent,
    stream::StopReason,
    tool::{ToolCall, ToolResult},
};
use pi_tui::{
    app::{AppCommand, PromptState, SelectorKind, TuiApp},
    keymap::TuiAction,
    transcript::{Transcript, TranscriptEntry},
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
