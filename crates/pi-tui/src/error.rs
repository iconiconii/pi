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
}
