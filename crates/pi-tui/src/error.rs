#![forbid(unsafe_code)]

use std::io;

#[derive(Debug, thiserror::Error)]
pub enum TuiError {
    #[error("{0}")]
    Core(#[from] pi_app_core::AppCoreError),
    #[error("{0}")]
    Runtime(#[from] pi_agent_runtime::RuntimeError),
    #[error("{0}")]
    Io(#[from] io::Error),
    #[error("a prompt is already running")]
    BusyPrompt,
    #[error("invalid model selector value {value}")]
    InvalidModelSelection { value: String },
    #[error("model selection is unavailable for mock sessions")]
    ModelSelectionUnavailableForMock,
    #[error("unsupported model provider {provider}")]
    UnsupportedModelProvider { provider: String },
    #[error("runtime was lost after a task crash and cannot accept new prompts: {message}")]
    RuntimeLost { message: String },
}
