use pi_tui::keymap::{Keymap, KeymapError, TuiAction};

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
fn user_binding_can_override_an_action() {
    let keymap = Keymap::with_user_bindings([(TuiAction::SubmitPrompt, vec!["ctrl+s"])])
        .expect("keymap should build");

    assert_eq!(keymap.resolve("enter"), None);
    assert_eq!(keymap.resolve("ctrl+s"), Some(TuiAction::SubmitPrompt));
}

#[test]
fn unknown_key_returns_no_action() {
    let keymap = Keymap::default();

    assert_eq!(keymap.resolve("ctrl+x"), None);
}

#[test]
fn duplicate_user_binding_reports_conflict() {
    let error = Keymap::with_user_bindings([
        (TuiAction::SubmitPrompt, vec!["ctrl+s"]),
        (TuiAction::Quit, vec!["ctrl+s"]),
    ])
    .expect_err("duplicate user key should fail");

    assert_eq!(
        error,
        KeymapError::DuplicateBinding {
            key: "ctrl+s".to_owned(),
            actions: vec![TuiAction::SubmitPrompt, TuiAction::Quit],
        }
    );
}
