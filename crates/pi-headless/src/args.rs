use std::path::PathBuf;

use clap::{Parser, ValueEnum};

#[derive(Debug, Clone, Parser)]
#[command(name = "pi")]
#[allow(clippy::struct_excessive_bools)]
pub struct Cli {
    #[arg(long, value_enum)]
    pub mode: Option<Mode>,
    #[arg(long)]
    pub interactive: bool,
    #[arg(long)]
    pub print: bool,
    #[arg(long = "list-models", num_args = 0..=1, value_name = "SEARCH")]
    pub list_models: Option<Option<String>>,
    #[arg(long = "config-check")]
    pub config_check: bool,
    #[arg(long = "list-sessions")]
    pub list_sessions: bool,
    #[arg(long = "show-session")]
    pub show_session: Option<String>,
    #[arg(long = "export-session")]
    pub export_session: Option<String>,
    #[arg(long = "export-format", value_enum)]
    pub export_format: Option<ExportFormat>,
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
        if self.print {
            Mode::Text
        } else {
            self.requested_mode()
        }
    }

    #[must_use]
    pub const fn requested_mode(&self) -> Mode {
        match self.mode {
            Some(mode) => mode,
            None => Mode::Text,
        }
    }

    #[must_use]
    pub fn entry_mode(&self) -> EntryMode {
        if self.interactive {
            return EntryMode::Interactive;
        }

        if self.mode.is_none()
            && !self.print
            && self.messages.is_empty()
            && !self.stdin
            && self.control_operation().is_none()
        {
            return EntryMode::Interactive;
        }

        EntryMode::Headless
    }

    #[must_use]
    pub fn control_operation(&self) -> Option<ControlOperation> {
        if let Some(search) = &self.list_models {
            return Some(ControlOperation::ListModels {
                search: search.clone(),
            });
        }

        if self.config_check {
            return Some(ControlOperation::ConfigCheck);
        }

        if self.list_sessions {
            return Some(ControlOperation::ListSessions);
        }

        if let Some(selector) = &self.show_session {
            return Some(ControlOperation::ShowSession {
                selector: selector.clone(),
            });
        }

        if let Some(selector) = &self.export_session {
            return Some(ControlOperation::ExportSession {
                selector: selector.clone(),
                format: self.export_format.unwrap_or(ExportFormat::Text),
            });
        }

        None
    }

    /// Validates argument combinations that are not enforced by clap parsing.
    ///
    /// # Errors
    ///
    /// Returns a validation error when flags are mutually exclusive or
    /// non-RPC output modes have no prompt source.
    pub fn validate(&self) -> Result<(), ValidationError> {
        let control_operation_count = self.control_operation_count();
        let has_control_operation = control_operation_count > 0;

        if control_operation_count > 1 {
            return Err(ValidationError::ControlOperationConflict);
        }

        if self.export_format.is_some() && self.export_session.is_none() {
            return Err(ValidationError::ExportFormatWithoutExportSession);
        }

        if has_control_operation && self.stdin {
            return Err(ValidationError::ControlOperationStdinConflict);
        }

        if has_control_operation && self.print {
            return Err(ValidationError::ControlOperationPrintConflict);
        }

        if has_control_operation && self.requested_mode() == Mode::Rpc {
            return Err(ValidationError::ControlOperationRpcConflict);
        }

        if self.no_tools && self.tools.is_some() {
            return Err(ValidationError::ToolsConflict);
        }

        if self.no_session && (self.session.is_some() || self.r#continue || self.fork.is_some()) {
            return Err(ValidationError::NoSessionConflict);
        }

        if self.print && self.requested_mode() != Mode::Text {
            return Err(ValidationError::PrintModeConflict);
        }

        if self.requested_mode() == Mode::Rpc && self.stdin {
            return Err(ValidationError::RpcStdinConflict);
        }

        if self.mock.is_some() && self.provider.is_some() {
            return Err(ValidationError::MockProviderConflict);
        }

        if self.mock.is_some() && self.model.is_some() {
            return Err(ValidationError::MockModelConflict);
        }

        if self.interactive {
            if !self.messages.is_empty() || self.stdin {
                return Err(ValidationError::InteractivePromptConflict);
            }

            if self.print || matches!(self.requested_mode(), Mode::Json | Mode::Rpc) {
                return Err(ValidationError::InteractiveModeConflict);
            }

            if has_control_operation {
                return Err(ValidationError::InteractiveControlConflict);
            }
        }

        if self.entry_mode() == EntryMode::Headless
            && matches!(self.effective_mode(), Mode::Text | Mode::Json)
            && self.messages.is_empty()
            && !self.stdin
            && !has_control_operation
        {
            return Err(ValidationError::MissingPrompt);
        }

        Ok(())
    }

    fn control_operation_count(&self) -> usize {
        usize::from(self.list_models.is_some())
            + usize::from(self.config_check)
            + usize::from(self.list_sessions)
            + usize::from(self.show_session.is_some())
            + usize::from(self.export_session.is_some())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EntryMode {
    Headless,
    Interactive,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ControlOperation {
    ListModels {
        search: Option<String>,
    },
    ConfigCheck,
    ListSessions,
    ShowSession {
        selector: String,
    },
    ExportSession {
        selector: String,
        format: ExportFormat,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, ValueEnum)]
pub enum ExportFormat {
    #[value(name = "text")]
    Text,
    #[value(name = "json")]
    Json,
}

impl ExportFormat {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Json => "json",
        }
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
    #[error("only one control operation can be used at a time")]
    ControlOperationConflict,
    #[error("--export-format can only be used with --export-session")]
    ExportFormatWithoutExportSession,
    #[error("control operations cannot be used with --stdin")]
    ControlOperationStdinConflict,
    #[error("control operations cannot be used with --print")]
    ControlOperationPrintConflict,
    #[error("control operations cannot be used with --mode rpc")]
    ControlOperationRpcConflict,
    #[error("--provider requires --model")]
    MissingModel,
    #[error("text and json modes require a prompt or --stdin")]
    MissingPrompt,
    #[error("--interactive cannot be used with prompt text or --stdin")]
    InteractivePromptConflict,
    #[error("--interactive cannot be used with --print or non-text modes")]
    InteractiveModeConflict,
    #[error("--interactive cannot be used with control operations")]
    InteractiveControlConflict,
}
