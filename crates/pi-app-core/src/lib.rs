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
pub use prompt_run::{PreparedPromptRun, PromptRunOptions, prepare_prompt_run};
pub use runtime_factory::{
    CoreMockArg, CoreProviderArg, ProviderSelection, RuntimeFactory, RuntimeFactoryOptions,
    select_provider, select_provider_from_env,
};
pub use session::{CoreSession, SessionSelection, select_session};
pub use tool_policy::ToolPolicy;
