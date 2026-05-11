use clap::{Parser, error::ErrorKind};
use pi_headless::{
    Cli, ControlOperation, EntryMode, ExportFormat, Mode, ProviderArg, ValidationError,
};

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

    assert_eq!(cli.mode, Some(Mode::Text));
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
fn parses_list_models_without_search() {
    let cli = Cli::parse_from(["pi", "--list-models"]);

    assert_eq!(
        cli.control_operation(),
        Some(ControlOperation::ListModels { search: None })
    );
}

#[test]
fn parses_list_models_with_search() {
    let cli = Cli::parse_from(["pi", "--list-models", "gpt-5"]);

    assert_eq!(
        cli.control_operation(),
        Some(ControlOperation::ListModels {
            search: Some("gpt-5".to_owned()),
        })
    );
}

#[test]
fn parses_config_check() {
    let cli = Cli::parse_from(["pi", "--config-check"]);

    assert_eq!(cli.control_operation(), Some(ControlOperation::ConfigCheck));
}

#[test]
fn parses_list_sessions() {
    let cli = Cli::parse_from(["pi", "--list-sessions"]);

    assert_eq!(
        cli.control_operation(),
        Some(ControlOperation::ListSessions)
    );
}

#[test]
fn parses_show_session() {
    let cli = Cli::parse_from(["pi", "--show-session", "abc123"]);

    assert_eq!(
        cli.control_operation(),
        Some(ControlOperation::ShowSession {
            selector: "abc123".to_owned(),
        })
    );
}

#[test]
fn parses_export_session_with_default_text_format() {
    let cli = Cli::parse_from(["pi", "--export-session", "abc123"]);

    assert_eq!(
        cli.control_operation(),
        Some(ControlOperation::ExportSession {
            selector: "abc123".to_owned(),
            format: ExportFormat::Text,
        })
    );
}

#[test]
fn parses_export_session_with_json_format() {
    let cli = Cli::parse_from([
        "pi",
        "--export-session",
        "abc123",
        "--export-format",
        "json",
    ]);

    assert_eq!(
        cli.control_operation(),
        Some(ControlOperation::ExportSession {
            selector: "abc123".to_owned(),
            format: ExportFormat::Json,
        })
    );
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

    assert_eq!(cli.mode, Some(Mode::Rpc));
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
fn validation_accepts_list_models_without_prompt() {
    let cli = Cli::parse_from(["pi", "--list-models"]);

    assert_eq!(cli.validate(), Ok(()));
}

#[test]
fn validation_accepts_config_check_without_prompt() {
    let cli = Cli::parse_from(["pi", "--config-check"]);

    assert_eq!(cli.validate(), Ok(()));
}

#[test]
fn validation_accepts_session_controls_without_prompt() {
    for args in [
        ["pi", "--list-sessions"].as_slice(),
        ["pi", "--show-session", "abc123"].as_slice(),
        ["pi", "--export-session", "abc123"].as_slice(),
    ] {
        let cli = Cli::parse_from(args);

        assert_eq!(cli.validate(), Ok(()));
    }
}

#[test]
fn validation_rejects_two_control_operations() {
    let cli = Cli::parse_from(["pi", "--list-models", "--config-check"]);

    assert_eq!(
        cli.validate().unwrap_err(),
        ValidationError::ControlOperationConflict
    );
}

#[test]
fn validation_rejects_export_format_without_export_session() {
    let cli = Cli::parse_from(["pi", "--export-format", "json", "hello"]);

    assert_eq!(
        cli.validate().unwrap_err(),
        ValidationError::ExportFormatWithoutExportSession
    );
}

#[test]
fn validation_rejects_list_models_with_stdin() {
    let cli = Cli::parse_from(["pi", "--list-models", "--stdin"]);

    assert_eq!(
        cli.validate().unwrap_err(),
        ValidationError::ControlOperationStdinConflict
    );
}

#[test]
fn validation_rejects_list_models_with_print() {
    let cli = Cli::parse_from(["pi", "--list-models", "--print"]);

    assert_eq!(
        cli.validate().unwrap_err(),
        ValidationError::ControlOperationPrintConflict
    );
}

#[test]
fn validation_rejects_list_models_with_rpc_mode() {
    let cli = Cli::parse_from(["pi", "--mode", "rpc", "--list-models"]);

    assert_eq!(
        cli.validate().unwrap_err(),
        ValidationError::ControlOperationRpcConflict
    );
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

#[test]
fn no_prompt_default_text_mode_enters_interactive() {
    let cli = Cli::parse_from(["pi"]);

    assert_eq!(cli.entry_mode(), EntryMode::Interactive);
    assert_eq!(cli.validate(), Ok(()));
}

#[test]
fn explicit_interactive_enters_interactive() {
    let cli = Cli::parse_from(["pi", "--interactive"]);

    assert_eq!(cli.entry_mode(), EntryMode::Interactive);
    assert_eq!(cli.validate(), Ok(()));
}

#[test]
fn interactive_rejects_prompt_text() {
    let cli = Cli::parse_from(["pi", "--interactive", "hello"]);

    assert_eq!(
        cli.validate().unwrap_err(),
        ValidationError::InteractivePromptConflict
    );
}

#[test]
fn interactive_rejects_json_mode() {
    let cli = Cli::parse_from(["pi", "--interactive", "--mode", "json"]);

    assert_eq!(
        cli.validate().unwrap_err(),
        ValidationError::InteractiveModeConflict
    );
}

#[test]
fn interactive_rejects_stdin() {
    let cli = Cli::parse_from(["pi", "--interactive", "--stdin"]);

    assert_eq!(
        cli.validate().unwrap_err(),
        ValidationError::InteractivePromptConflict
    );
}
