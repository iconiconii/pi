#![forbid(unsafe_code)]
#![allow(clippy::module_name_repetitions)]

pub mod error;

mod auth_file;
mod paths;
mod safe_write;
mod settings;

pub use auth_file::{AuthFile, AuthFileCredential};
pub use error::AppConfigError;
pub use paths::{AgentPaths, PathEnv};
pub use settings::{HeadlessSettings, SettingsFile};
