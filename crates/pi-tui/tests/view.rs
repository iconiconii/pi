use pi_tui::{
    app::{PromptState, TuiApp},
    keymap::TuiAction,
    view::render_app,
};
use ratatui::{Terminal, backend::TestBackend};

#[test]
fn idle_app_renders_transcript_input_and_footer() {
    let mut app = TuiApp::new("openai-text", "openai-text");
    app.input_mut().insert("draft");

    let screen = render_to_string(&app, 80, 12);

    assert!(screen.contains("Transcript"));
    assert!(screen.contains("Input"));
    assert!(screen.contains("draft"));
    assert!(screen.contains("Idle"));
}

#[test]
fn running_app_renders_running_status() {
    let mut app = TuiApp::new("openai-text", "openai-text");
    app.input_mut().insert("hello");
    app.apply_action(TuiAction::SubmitPrompt);

    let screen = render_to_string(&app, 80, 12);

    assert_eq!(app.state(), PromptState::Running);
    assert!(screen.contains("Running"));
    assert!(screen.contains("You: hello"));
}

#[test]
fn error_app_renders_error_status() {
    let mut app = TuiApp::new("openai-text", "openai-text");
    app.fail_prompt("provider failed");

    let screen = render_to_string(&app, 80, 12);

    assert!(screen.contains("Error"));
    assert!(screen.contains("provider failed"));
}

#[test]
fn narrow_width_does_not_panic() {
    let app = TuiApp::new("openai-text", "openai-text");

    let screen = render_to_string(&app, 16, 8);

    assert!(!screen.is_empty());
}

#[test]
fn footer_includes_provider_model_and_key_hints() {
    let app = TuiApp::new("openai-text", "openai-text");

    let screen = render_to_string(&app, 80, 12);

    assert!(screen.contains("openai-text/openai-text"));
    assert!(screen.contains("Enter submit"));
    assert!(screen.contains("Esc abort"));
    assert!(screen.contains("Ctrl+D quit"));
}

fn render_to_string(app: &TuiApp, width: u16, height: u16) -> String {
    let backend = TestBackend::new(width, height);
    let mut terminal = Terminal::new(backend).expect("terminal should construct");
    terminal
        .draw(|frame| render_app(frame, app))
        .expect("draw should succeed");

    terminal.backend().to_string()
}
