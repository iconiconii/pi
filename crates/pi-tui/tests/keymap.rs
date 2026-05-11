use pi_tui::keymap::{Keymap, KeymapError, KeymapMode, TuiAction};

#[test]
fn default_key_resolves_submit_prompt() {
    let keymap = Keymap::default();

    assert_eq!(keymap.resolve("enter"), Some(TuiAction::SubmitPrompt));
}

#[test]
fn default_key_resolves_abort_prompt() {
    let keymap = Keymap::default();

    assert_eq!(keymap.resolve("escape"), Some(TuiAction::AbortPrompt));
}

#[test]
fn default_key_resolves_quit() {
    let keymap = Keymap::default();

    assert_eq!(keymap.resolve("ctrl+d"), Some(TuiAction::Quit));
}

#[test]
fn default_keys_resolve_transcript_scroll_actions() {
    let keymap = Keymap::default();

    assert_eq!(
        keymap.resolve("pageup"),
        Some(TuiAction::ScrollTranscriptPageUp)
    );
    assert_eq!(
        keymap.resolve("pagedown"),
        Some(TuiAction::ScrollTranscriptPageDown)
    );
    assert_eq!(
        keymap.resolve("ctrl+home"),
        Some(TuiAction::ScrollTranscriptToTop)
    );
    assert_eq!(
        keymap.resolve("ctrl+end"),
        Some(TuiAction::ScrollTranscriptToBottom)
    );
    assert_eq!(keymap.resolve("ctrl+d"), Some(TuiAction::Quit));
}

#[test]
fn normal_pageup_remains_transcript_scroll() {
    let keymap = Keymap::default();

    assert_eq!(
        keymap.resolve_in_mode("pageup", KeymapMode::Normal),
        Some(TuiAction::ScrollTranscriptPageUp)
    );
}

#[test]
fn selector_mode_pageup_resolves_selector_page_up() {
    let keymap = Keymap::default();

    assert_eq!(
        keymap.resolve_in_mode("pageup", KeymapMode::Selector),
        Some(TuiAction::SelectorPageUp)
    );
}

#[test]
fn ctrl_s_and_ctrl_m_open_selectors_in_normal_mode() {
    let keymap = Keymap::default();

    assert_eq!(
        keymap.resolve_in_mode("ctrl+s", KeymapMode::Normal),
        Some(TuiAction::OpenSessionSelector)
    );
    assert_eq!(
        keymap.resolve_in_mode("ctrl+m", KeymapMode::Normal),
        Some(TuiAction::OpenModelSelector)
    );
}

#[test]
fn login_and_logout_actions_resolve_in_normal_mode() {
    let keymap = Keymap::default();

    assert_eq!(
        keymap.resolve_in_mode("ctrl+l", KeymapMode::Normal),
        Some(TuiAction::OpenLogin)
    );
    assert_eq!(
        keymap.resolve_in_mode("ctrl+o", KeymapMode::Normal),
        Some(TuiAction::OpenLogout)
    );
    assert_eq!(keymap.resolve_in_mode("ctrl+l", KeymapMode::Selector), None);
    assert_eq!(keymap.resolve_in_mode("ctrl+o", KeymapMode::Selector), None);
}

#[test]
fn auth_entry_actions_resolve_without_normal_mode_conflicts() {
    let keymap = Keymap::default();

    assert_eq!(
        keymap.resolve_in_mode("enter", KeymapMode::AuthEntry),
        Some(TuiAction::AuthSubmit)
    );
    assert_eq!(
        keymap.resolve_in_mode("escape", KeymapMode::AuthEntry),
        Some(TuiAction::AuthCancel)
    );
    assert_eq!(
        keymap.resolve_in_mode("backspace", KeymapMode::AuthEntry),
        Some(TuiAction::AuthDeleteBackward)
    );

    assert_eq!(
        keymap.resolve_in_mode("enter", KeymapMode::Normal),
        Some(TuiAction::SubmitPrompt)
    );
    assert_eq!(
        keymap.resolve_in_mode("escape", KeymapMode::Normal),
        Some(TuiAction::AbortPrompt)
    );
    assert_eq!(
        keymap.resolve_in_mode("backspace", KeymapMode::Normal),
        Some(TuiAction::DeleteBackward)
    );
}

#[test]
fn alt_m_opens_model_selector_in_normal_mode_without_selector_conflict() {
    let keymap = Keymap::default();

    assert_eq!(
        keymap.resolve_in_mode("alt+m", KeymapMode::Normal),
        Some(TuiAction::OpenModelSelector)
    );
    assert_eq!(keymap.resolve_in_mode("alt+m", KeymapMode::Selector), None);
}

#[test]
fn enter_escape_backspace_selector_actions_do_not_conflict_with_normal_mode() {
    let keymap = Keymap::default();

    assert_eq!(
        keymap.resolve_in_mode("enter", KeymapMode::Normal),
        Some(TuiAction::SubmitPrompt)
    );
    assert_eq!(
        keymap.resolve_in_mode("enter", KeymapMode::Selector),
        Some(TuiAction::SelectorConfirm)
    );
    assert_eq!(
        keymap.resolve_in_mode("escape", KeymapMode::Normal),
        Some(TuiAction::AbortPrompt)
    );
    assert_eq!(
        keymap.resolve_in_mode("escape", KeymapMode::Selector),
        Some(TuiAction::SelectorCancel)
    );
    assert_eq!(
        keymap.resolve_in_mode("backspace", KeymapMode::Normal),
        Some(TuiAction::DeleteBackward)
    );
    assert_eq!(
        keymap.resolve_in_mode("backspace", KeymapMode::Selector),
        Some(TuiAction::SelectorDeleteBackward)
    );
}

#[test]
fn user_binding_can_override_an_action() {
    let keymap = Keymap::with_user_bindings([(TuiAction::SubmitPrompt, vec!["ctrl+j"])])
        .expect("keymap should build");

    assert_eq!(keymap.resolve("enter"), None);
    assert_eq!(keymap.resolve("ctrl+j"), Some(TuiAction::SubmitPrompt));
}

#[test]
fn user_binding_can_override_selector_action_in_selector_mode() {
    let keymap = Keymap::with_user_bindings([(TuiAction::SelectorConfirm, vec!["ctrl+y"])])
        .expect("keymap should build");

    assert_eq!(keymap.resolve_in_mode("enter", KeymapMode::Selector), None);
    assert_eq!(
        keymap.resolve_in_mode("ctrl+y", KeymapMode::Selector),
        Some(TuiAction::SelectorConfirm)
    );
    assert_eq!(keymap.resolve_in_mode("ctrl+y", KeymapMode::Normal), None);
}

#[test]
fn unknown_key_returns_no_action() {
    let keymap = Keymap::default();

    assert_eq!(keymap.resolve("ctrl+x"), None);
}

#[test]
fn duplicate_user_binding_reports_conflict() {
    let error = Keymap::with_user_bindings([
        (TuiAction::SubmitPrompt, vec!["ctrl+x"]),
        (TuiAction::Quit, vec!["ctrl+x"]),
    ])
    .expect_err("duplicate user key should fail");

    assert_eq!(
        error,
        KeymapError::DuplicateBinding {
            key: "ctrl+x".to_owned(),
            actions: vec![TuiAction::SubmitPrompt, TuiAction::Quit],
        }
    );
}
