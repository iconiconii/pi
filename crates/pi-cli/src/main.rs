#![forbid(unsafe_code)]

use std::process::ExitCode;

use clap::Parser;
use pi_headless::{Cli, EntryMode, MockArg, ProviderArg};
use pi_tui::{TuiMockArg, TuiOptions, TuiProviderArg, TuiSessionSelection};

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    let cli = match Cli::try_parse_from(std::env::args_os()) {
        Ok(cli) => cli,
        Err(error) => {
            let exit_code = error.exit_code();
            let _ = error.print();
            return clap_exit_code(exit_code);
        }
    };

    if cli.entry_mode() == EntryMode::Interactive && cli.validate().is_ok() {
        let options = tui_options_from_cli(&cli);
        return pi_tui::main(options).await;
    }

    pi_headless::run_cli(cli).await
}

fn clap_exit_code(code: i32) -> ExitCode {
    u8::try_from(code).map_or(ExitCode::FAILURE, ExitCode::from)
}

fn tui_options_from_cli(cli: &Cli) -> TuiOptions {
    TuiOptions {
        cwd: cli.cwd.clone(),
        session_dir: cli.session_dir.clone(),
        provider: cli.provider.map(provider_arg),
        mock: cli.mock.map(mock_arg),
        model: cli.model.clone(),
        session_selection: session_selection(cli),
        no_context_files: cli.no_context_files,
        no_tools: cli.no_tools,
        no_builtin_tools: cli.no_builtin_tools,
        tool_allowlist: cli.tools.as_deref().map(parse_tool_allowlist),
        system_prompt: cli.system_prompt.clone(),
        append_system_prompt: cli.append_system_prompt.clone(),
        ..TuiOptions::default()
    }
}

fn session_selection(cli: &Cli) -> TuiSessionSelection {
    if cli.no_session {
        return TuiSessionSelection::NoSession;
    }

    if let Some(selector) = &cli.fork {
        return TuiSessionSelection::Fork(selector.clone());
    }

    if let Some(selector) = &cli.session {
        return TuiSessionSelection::Open(selector.clone());
    }

    if cli.r#continue {
        return TuiSessionSelection::ContinueLatest;
    }

    TuiSessionSelection::New
}

const fn provider_arg(provider: ProviderArg) -> TuiProviderArg {
    match provider {
        ProviderArg::OpenAi => TuiProviderArg::OpenAi,
    }
}

const fn mock_arg(mock: MockArg) -> TuiMockArg {
    match mock {
        MockArg::OpenAiText => TuiMockArg::OpenAiText,
    }
}

fn parse_tool_allowlist(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect()
}
