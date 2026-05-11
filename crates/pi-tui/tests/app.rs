use pi_ai_types::{
    runtime::RuntimeEvent,
    stream::StopReason,
    tool::{ToolCall, ToolResult},
};
use pi_tui::{
    app::{AppCommand, PromptState, TuiApp},
    keymap::TuiAction,
    transcript::TranscriptEntry,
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

fn running_app() -> TuiApp {
    let mut app = TuiApp::new("openai-text", "openai-text");
    app.input_mut().insert("hello");
    app.apply_action(TuiAction::SubmitPrompt);
    app
}
