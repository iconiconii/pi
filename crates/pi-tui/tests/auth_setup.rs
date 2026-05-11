use pi_tui::auth_setup::{SecretInput, TuiAuthSetupError};

#[test]
fn secret_input_masks_value() {
    let mut input = SecretInput::new();
    input.push_char('s');
    input.push_char('k');
    input.push_char('-');
    input.push_char('密');

    assert_eq!(input.value(), "sk-密");
    assert_eq!(input.masked(), "****");
}

#[test]
fn empty_secret_is_invalid() {
    let mut input = SecretInput::new();
    assert_eq!(input.validated_value(), Err(TuiAuthSetupError::EmptyApiKey));

    input.push_char(' ');
    input.push_char('\t');
    assert_eq!(input.validated_value(), Err(TuiAuthSetupError::EmptyApiKey));
}

#[test]
fn secret_input_debug_is_redacted() {
    let mut input = SecretInput::new();
    input.push_str("sk-phase5d-sentinel-secret");

    let debug = format!("{input:?}");

    assert!(!debug.contains("sk-phase5d-sentinel-secret"));
    assert!(debug.contains("<redacted>"));
}
