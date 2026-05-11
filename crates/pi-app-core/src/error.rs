#![forbid(unsafe_code)]

use std::{io, path::PathBuf};

use pi_agent_runtime::RuntimeError;
use pi_ai_provider::ProviderError;
use pi_app_config::AppConfigError;
use pi_auth_config::AuthConfigError;
use pi_model_resolver::ModelResolverError;
use pi_session::SessionError;

#[derive(Debug, thiserror::Error)]
pub enum AppCoreError {
    #[error("{0}")]
    AppConfig(#[from] AppConfigError),
    #[error("{0}")]
    Auth(#[from] AuthConfigError),
    #[error("{0}")]
    ModelResolver(#[from] ModelResolverError),
    #[error("{0}")]
    Provider(#[from] ProviderError),
    #[error("invalid provider selection")]
    InvalidProviderSelection,
    #[error("missing --model for live provider")]
    MissingModel,
    #[error("unsupported provider setup: {provider}")]
    UnsupportedProviderSetup { provider: String },
    #[error("API key cannot be empty")]
    EmptyApiKey,
    #[error("default model {provider}/{model} is unavailable")]
    DefaultModelUnavailable { provider: String, model: String },
    #[error("model {provider}/{model} is not prompt-capable")]
    ModelNotPromptCapable { provider: String, model: String },
    #[error("failed to read context file {path}: {source}")]
    ContextFileRead {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("failed to read context directory {path}: {source}")]
    ContextDirectoryRead {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("ambiguous session id prefix {partial_id}")]
    AmbiguousSessionId { partial_id: String },
    #[error("session id prefix {partial_id} did not match any session in {session_dir}")]
    SessionIdNotFound {
        partial_id: String,
        session_dir: PathBuf,
    },
    #[error("no valid sessions found in {session_dir}")]
    NoSessions { session_dir: PathBuf },
    #[error("invalid session selector {selector}")]
    InvalidSessionSelector { selector: String },
    #[error("--no-tools cannot be combined with --tools")]
    ToolsAllowlistConflict,
    #[error("unknown tool name: {name}")]
    UnknownToolName { name: String },
    #[error("{0}")]
    Runtime(#[from] RuntimeError),
    #[error("{0}")]
    Session(#[from] SessionError),
    #[error("{0}")]
    Io(#[from] io::Error),
}
