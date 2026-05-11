#![forbid(unsafe_code)]
#![allow(clippy::module_name_repetitions)]

pub mod config;
pub mod context;
pub mod error;
pub mod prompt_run;
pub mod runtime_factory;
pub mod session;
pub mod system_prompt;
pub mod tool_policy;

pub use config::{CoreConfig, CoreConfigOptions};
pub use error::AppCoreError;
pub use prompt_run::{
    PreparedPromptRun, PromptRunOptions, append_runtime_model_change, prepare_prompt_run,
};
pub use runtime_factory::{
    CoreMockArg, CoreModelCatalogRow, CoreProviderArg, ProviderSelection, RuntimeFactory,
    RuntimeFactoryOptions, list_supported_model_rows, select_provider, select_provider_from_env,
};
pub use session::{
    CoreSession, CoreSessionSummary, SessionSelection, list_core_sessions, select_session,
};
pub use tool_policy::ToolPolicy;
