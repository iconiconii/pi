use std::path::PathBuf;

use clap::{Parser, ValueEnum};

#[derive(Debug, Clone, Parser)]
#[command(name = "pi")]
#[allow(clippy::struct_excessive_bools)]
pub struct Cli {
    #[arg(long, value_enum, default_value_t = Mode::Text)]
    pub mode: Mode,
    #[arg(long)]
    pub print: bool,
    #[arg(long, value_enum)]
    pub provider: Option<ProviderArg>,
    #[arg(long)]
    pub model: Option<String>,
    #[arg(long)]
    pub mock: Option<MockArg>,
    #[arg(long)]
    pub session: Option<String>,
    #[arg(long)]
    pub session_dir: Option<PathBuf>,
    #[arg(long)]
    pub r#continue: bool,
    #[arg(long)]
    pub fork: Option<String>,
    #[arg(long)]
    pub no_session: bool,
    #[arg(long)]
    pub system_prompt: Option<String>,
    #[arg(long = "append-system-prompt")]
    pub append_system_prompt: Vec<String>,
    #[arg(long)]
    pub no_context_files: bool,
    #[arg(long)]
    pub tools: Option<String>,
    #[arg(long)]
    pub no_tools: bool,
    #[arg(long)]
    pub no_builtin_tools: bool,
    #[arg(long)]
    pub cwd: Option<PathBuf>,
    #[arg(long)]
    pub stdin: bool,
    pub messages: Vec<String>,
}

impl Cli {
    #[must_use]
    pub const fn effective_mode(&self) -> Mode {
        if self.print { Mode::Text } else { self.mode }
    }

    /// Validates argument combinations that are not enforced by clap parsing.
    ///
    /// # Errors
    ///
    /// Returns a validation error when flags are mutually exclusive or
    /// non-RPC output modes have no prompt source.
    pub fn validate(&self) -> Result<(), ValidationError> {
        if self.no_tools && self.tools.is_some() {
            return Err(ValidationError::ToolsConflict);
        }

        if self.no_session && (self.session.is_some() || self.r#continue || self.fork.is_some()) {
            return Err(ValidationError::NoSessionConflict);
        }

        if self.print && self.mode != Mode::Text {
            return Err(ValidationError::PrintModeConflict);
        }

        if self.mode == Mode::Rpc && self.stdin {
            return Err(ValidationError::RpcStdinConflict);
        }

        if self.mock.is_some() && self.provider.is_some() {
            return Err(ValidationError::MockProviderConflict);
        }

        if self.mock.is_some() && self.model.is_some() {
            return Err(ValidationError::MockModelConflict);
        }

        if matches!(self.effective_mode(), Mode::Text | Mode::Json)
            && self.messages.is_empty()
            && !self.stdin
        {
            return Err(ValidationError::MissingPrompt);
        }

        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, ValueEnum)]
pub enum Mode {
    #[value(name = "text")]
    Text,
    #[value(name = "json")]
    Json,
    #[value(name = "rpc")]
    Rpc,
}

impl std::fmt::Display for Mode {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Text => formatter.write_str("text"),
            Self::Json => formatter.write_str("json"),
            Self::Rpc => formatter.write_str("rpc"),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, ValueEnum)]
pub enum ProviderArg {
    #[value(name = "openai")]
    OpenAi,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, ValueEnum)]
pub enum MockArg {
    #[value(name = "openai-text")]
    OpenAiText,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
pub enum ValidationError {
    #[error("--no-tools cannot be used with --tools")]
    ToolsConflict,
    #[error("--no-session cannot be used with --session, --continue, or --fork")]
    NoSessionConflict,
    #[error("--print cannot be used with non-text modes")]
    PrintModeConflict,
    #[error("--mode rpc cannot be used with --stdin")]
    RpcStdinConflict,
    #[error("--mock cannot be used with --provider")]
    MockProviderConflict,
    #[error("--mock cannot be used with --model")]
    MockModelConflict,
    #[error("--provider requires --model")]
    MissingModel,
    #[error("text and json modes require a prompt or --stdin")]
    MissingPrompt,
}
