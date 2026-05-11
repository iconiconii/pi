use clap::{Parser, error::ErrorKind};
use pi_headless::{Cli, Mode, ProviderArg, ValidationError};

#[test]
fn parses_text_mode_prompt() {
    let cli = Cli::parse_from([
        "pi",
        "--mode",
        "text",
        "--provider",
        "openai",
        "--model",
        "gpt-5",
        "hello",
    ]);

    assert_eq!(cli.mode, Mode::Text);
    assert_eq!(cli.provider, Some(ProviderArg::OpenAi));
    assert_eq!(cli.model.as_deref(), Some("gpt-5"));
    assert_eq!(cli.messages, vec!["hello"]);
}

#[test]
fn print_is_text_mode_alias() {
    let cli = Cli::parse_from([
        "pi",
        "--print",
        "--provider",
        "openai",
        "--model",
        "gpt-5",
        "hello",
    ]);

    assert_eq!(cli.effective_mode(), Mode::Text);
}

#[test]
fn api_key_flag_is_rejected() {
    let error = Cli::try_parse_from(["pi", "--api-key", "sk-secret", "hello"]).unwrap_err();

    assert_eq!(error.kind(), ErrorKind::UnknownArgument);
}

#[test]
fn rpc_mode_does_not_require_prompt_text() {
    let cli = Cli::parse_from([
        "pi",
        "--mode",
        "rpc",
        "--provider",
        "openai",
        "--model",
        "gpt-5",
    ]);

    assert_eq!(cli.mode, Mode::Rpc);
    assert!(cli.messages.is_empty());
}

#[test]
fn validation_rejects_tools_with_no_tools() {
    let cli = Cli::parse_from(["pi", "--tools", "shell", "--no-tools", "hello"]);

    assert_eq!(cli.validate().unwrap_err(), ValidationError::ToolsConflict);
}

#[test]
fn validation_rejects_session_with_no_session() {
    let cli = Cli::parse_from(["pi", "--session", "abc", "--no-session", "hello"]);

    assert_eq!(
        cli.validate().unwrap_err(),
        ValidationError::NoSessionConflict
    );
}

#[test]
fn validation_rejects_continue_with_no_session() {
    let cli = Cli::parse_from(["pi", "--continue", "--no-session", "hello"]);

    assert_eq!(
        cli.validate().unwrap_err(),
        ValidationError::NoSessionConflict
    );
}

#[test]
fn validation_rejects_fork_with_no_session() {
    let cli = Cli::parse_from(["pi", "--fork", "abc", "--no-session", "hello"]);

    assert_eq!(
        cli.validate().unwrap_err(),
        ValidationError::NoSessionConflict
    );
}

#[test]
fn validation_rejects_mock_with_provider() {
    let cli = Cli::parse_from([
        "pi",
        "--mock",
        "openai-text",
        "--provider",
        "openai",
        "--model",
        "gpt-5",
        "hello",
    ]);

    assert_eq!(
        cli.validate().unwrap_err(),
        ValidationError::MockProviderConflict
    );
}

#[test]
fn validation_rejects_mock_with_model() {
    let cli = Cli::parse_from(["pi", "--mock", "openai-text", "--model", "gpt-5", "hello"]);

    assert_eq!(
        cli.validate().unwrap_err(),
        ValidationError::MockModelConflict
    );
}

#[test]
fn validation_accepts_live_provider_without_model_for_later_fallback_resolution() {
    let cli = Cli::parse_from(["pi", "--provider", "openai", "hello"]);

    assert_eq!(cli.validate(), Ok(()));
}

#[test]
fn validation_rejects_rpc_mode_with_stdin() {
    let cli = Cli::parse_from(["pi", "--mode", "rpc", "--stdin"]);

    assert_eq!(
        cli.validate().unwrap_err(),
        ValidationError::RpcStdinConflict
    );
}

#[test]
fn validation_rejects_print_with_json_mode() {
    let cli = Cli::parse_from(["pi", "--print", "--mode", "json", "hello"]);

    assert_eq!(
        cli.validate().unwrap_err(),
        ValidationError::PrintModeConflict
    );
}

#[test]
fn validation_rejects_print_with_rpc_mode() {
    let cli = Cli::parse_from(["pi", "--print", "--mode", "rpc"]);

    assert_eq!(
        cli.validate().unwrap_err(),
        ValidationError::PrintModeConflict
    );
}

#[test]
fn validation_accepts_print_with_text_mode() {
    let cli = Cli::parse_from(["pi", "--print", "--mode", "text", "hello"]);

    assert_eq!(cli.validate(), Ok(()));
}

#[test]
fn validation_rejects_text_mode_without_prompt_or_stdin() {
    let cli = Cli::parse_from(["pi", "--mode", "text"]);

    assert_eq!(cli.validate().unwrap_err(), ValidationError::MissingPrompt);
}

#[test]
fn validation_rejects_json_mode_without_prompt_or_stdin() {
    let cli = Cli::parse_from(["pi", "--mode", "json"]);

    assert_eq!(cli.validate().unwrap_err(), ValidationError::MissingPrompt);
}

#[test]
fn validation_accepts_text_mode_with_stdin() {
    let cli = Cli::parse_from(["pi", "--mode", "text", "--stdin"]);

    assert_eq!(cli.validate(), Ok(()));
}
