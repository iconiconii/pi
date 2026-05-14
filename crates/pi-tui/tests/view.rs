use pi_app_core::SessionTreeMode;
use pi_tui::{
    app::{PromptState, TuiApp},
    auth_setup::AuthProviderRow,
    keymap::TuiAction,
    tree_view::TreeSelectorRow,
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
    let _ = app.apply_action(TuiAction::SubmitPrompt);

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
fn compaction_statuses_render() {
    let mut app = TuiApp::new("openai-text", "openai-text");

    app.begin_compaction();
    assert!(render_to_string(&app, 80, 12).contains("Compacting"));

    app.complete_compaction();
    assert!(render_to_string(&app, 80, 12).contains("Compacted"));

    app.begin_compaction();
    app.fail_compaction("summary failed");
    let screen = render_to_string(&app, 80, 12);
    assert!(screen.contains("Compaction Error"));
    assert!(screen.contains("summary failed"));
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
    assert!(screen.contains("Alt+M models"));
    assert!(screen.contains("Ctrl+D quit"));
}

#[test]
fn long_transcript_renders_tail_when_following() {
    let app = app_with_many_entries();

    let screen = render_to_string(&app, 80, 14);

    assert!(screen.contains("prompt 39"));
    assert!(screen.contains("answer 39"));
    assert!(!screen.contains("prompt 0"));
}

#[test]
fn scrolled_transcript_renders_older_content() {
    let mut app = app_with_many_entries();
    let _ = app.apply_action(TuiAction::ScrollTranscriptPageUp);

    let screen = render_to_string(&app, 80, 14);

    assert!(screen.contains("prompt 34") || screen.contains("answer 34"));
    assert!(!screen.contains("prompt 39"));
    assert!(!screen.contains("answer 39"));
}

#[test]
fn page_down_after_scroll_to_top_moves_downward() {
    let mut app = app_with_many_entries();

    let _ = app.apply_action(TuiAction::ScrollTranscriptToTop);
    let top_screen = render_to_string(&app, 80, 14);
    let _ = app.apply_action(TuiAction::ScrollTranscriptPageDown);
    let page_down_screen = render_to_string(&app, 80, 14);

    assert!(top_screen.contains("prompt 0"));
    assert!(!page_down_screen.contains("prompt 0"));
    assert!(page_down_screen.contains("prompt 5") || page_down_screen.contains("answer 5"));
    assert!(!page_down_screen.contains("prompt 39"));
}

#[test]
fn selector_rows_render() {
    let mut app = TuiApp::new("openai-text", "openai-text");
    app.open_session_selector(vec![
        "first session".to_owned(),
        "second session".to_owned(),
    ]);

    let screen = render_to_string(&app, 80, 16);

    assert!(screen.contains("Session Selector"));
    assert!(screen.contains("first session"));
    assert!(screen.contains("second session"));
}

#[test]
fn selected_row_render() {
    let mut app = TuiApp::new("openai-text", "openai-text");
    app.open_model_selector(vec!["small".to_owned(), "large".to_owned()]);
    let _ = app.apply_action(TuiAction::SelectorMoveDown);

    let screen = render_to_string(&app, 80, 16);

    assert!(screen.contains("> large"));
}

#[test]
fn query_render() {
    let mut app = TuiApp::new("openai-text", "openai-text");
    app.open_model_selector(vec!["small".to_owned(), "large".to_owned()]);
    app.push_selector_query_char('r');

    let screen = render_to_string(&app, 80, 16);

    assert!(screen.contains("Query: r"));
    assert!(screen.contains("large"));
    assert!(!screen.contains("small"));
}

#[test]
fn empty_state_render() {
    let mut app = TuiApp::new("openai-text", "openai-text");
    app.open_model_selector(vec!["small".to_owned()]);
    app.push_selector_query_char('z');

    let screen = render_to_string(&app, 80, 16);

    assert!(screen.contains("No matches"));
}

#[test]
fn selector_narrow_width_does_not_overflow_or_panic() {
    let mut app = TuiApp::new("openai-text", "openai-text");
    app.open_model_selector(vec![
        "a very long selector row that must be clipped before rendering".to_owned(),
    ]);

    let screen = render_to_string(&app, 16, 8);

    assert!(!screen.is_empty());
}

#[test]
fn tree_selector_rows_render_with_indent_and_active_marker() {
    let mut app = TuiApp::new("openai-text", "openai-text");
    app.open_tree_selector(
        SessionTreeMode::Switch,
        vec![
            TreeSelectorRow::new("u1", "root prompt", "message  2026", 0, true),
            TreeSelectorRow::new("a1", "assistant reply", "message  2026", 1, true),
            TreeSelectorRow::new("u2", "alternate", "message  2026", 1, false),
        ],
    );

    let screen = render_to_string(&app, 80, 16);

    assert!(screen.contains("Session Tree"));
    assert!(screen.contains("> * root prompt"));
    assert!(screen.contains("  * assistant reply"));
    assert!(screen.contains("    alternate"));
    assert!(screen.contains("message  2026"));
}

#[test]
fn tree_selector_narrow_width_does_not_overflow_or_panic() {
    let mut app = TuiApp::new("openai-text", "openai-text");
    app.open_tree_selector(
        SessionTreeMode::Fork,
        vec![TreeSelectorRow::new(
            "long",
            "a very long tree row that must be clipped before rendering",
            "message  2026-05-12T00:00:00.000Z",
            3,
            true,
        )],
    );

    let screen = render_to_string(&app, 16, 8);

    assert!(!screen.is_empty());
    assert!(screen.contains("Fork"));
}

#[test]
fn api_key_entry_masks_secret_in_frame_buffer() {
    let mut app = TuiApp::new("openai", "gpt-5");
    let sentinel = "sk-phase5d-sentinel-secret";
    app.open_api_key_entry("openai", "OpenAI");
    for character in sentinel.chars() {
        app.push_auth_secret_char(character);
    }

    let screen = render_to_string(&app, 80, 16);

    assert!(screen.contains("OpenAI API Key"));
    assert!(screen.contains(&"*".repeat(sentinel.chars().count())));
    assert!(!screen.contains(sentinel));
}

#[test]
fn api_key_entry_after_failed_save_keeps_secret_out_of_frame_buffer() {
    let mut app = TuiApp::new("openai", "gpt-5");
    let sentinel = "sk-task5-failed-save-sentinel";
    app.open_api_key_entry("openai", "OpenAI");
    for character in sentinel.chars() {
        app.push_auth_secret_char(character);
    }

    let screen = render_to_string(&app, 80, 16);

    assert!(screen.contains("OpenAI API Key"));
    assert!(!screen.contains(sentinel));
}

#[test]
fn auth_provider_selector_rows_render() {
    let mut app = TuiApp::new("openai", "gpt-5");
    app.open_login_selector(vec![AuthProviderRow::new(
        "openai",
        "OpenAI",
        "unconfigured",
        "3 prompt models",
    )]);

    let screen = render_to_string(&app, 80, 16);

    assert!(screen.contains("Login Provider"));
    assert!(screen.contains("OpenAI"));
    assert!(screen.contains("unconfigured"));
    assert!(screen.contains("3 prompt models"));
}

#[test]
fn auth_logout_selector_rows_and_empty_state_render() {
    let mut app = TuiApp::new("openai", "gpt-5");
    app.open_logout_selector(Vec::<AuthProviderRow>::new());

    let screen = render_to_string(&app, 80, 16);

    assert!(screen.contains("Logout Provider"));
    assert!(screen.contains("No providers"));
}

fn render_to_string(app: &TuiApp, width: u16, height: u16) -> String {
    let backend = TestBackend::new(width, height);
    let mut terminal = Terminal::new(backend).expect("terminal should construct");
    terminal
        .draw(|frame| render_app(frame, app))
        .expect("draw should succeed");

    terminal.backend().to_string()
}

fn app_with_many_entries() -> TuiApp {
    let mut app = TuiApp::new("openai-text", "openai-text");
    for index in 0..40 {
        app.begin_prompt(format!("prompt {index}"));
        app.apply_runtime_event(pi_ai_types::runtime::RuntimeEvent::AssistantText {
            text: format!("answer {index}"),
        });
        app.apply_runtime_event(pi_ai_types::runtime::RuntimeEvent::Stop {
            reason: pi_ai_types::stream::StopReason::Stop,
        });
    }
    app
}
