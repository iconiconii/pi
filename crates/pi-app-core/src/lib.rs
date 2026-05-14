#![forbid(unsafe_code)]
#![allow(clippy::module_name_repetitions)]

pub mod compaction;
pub mod config;
pub mod context;
pub mod error;
pub mod prompt_run;
pub mod provider_setup;
pub mod runtime_factory;
pub mod session;
pub mod session_control;
pub mod system_prompt;
pub mod tool_policy;

pub use compaction::{
    CompactionFileOps, CompactionPreparation, CompactionSettings, CutPoint,
    estimate_context_tokens, estimate_tokens, find_cut_point, prepare_compaction,
    serialize_conversation,
};
pub use config::{CoreConfig, CoreConfigOptions};
pub use error::AppCoreError;
pub use prompt_run::{
    PreparedPromptRun, PromptRunOptions, append_runtime_model_change, prepare_prompt_run,
};
pub use provider_setup::{
    CoreAuthKind, CoreAuthSource, CoreProviderSetupRow, list_provider_setup_rows, logout_provider,
    persist_default_model_for_provider, save_provider_api_key,
};
pub use runtime_factory::{
    CoreMockArg, CoreModelCatalogRow, CoreProviderArg, OPENAI_SETUP_DEFAULT_MODEL,
    ProviderSelection, RuntimeFactory, RuntimeFactoryOptions, is_openai_prompt_capable_model,
    list_supported_model_rows, select_provider, select_provider_from_env,
};
pub use session::{
    CoreSession, CoreSessionSummary, SessionSelection, list_core_sessions, select_session,
};
pub use session_control::{
    CompactionSummarizer, CompactionSummaryRequest, CoreCompactionResult, CoreSessionTreeRow,
    ProviderCompactionSummarizer, SessionTreeMode, append_session_name, append_store_session_name,
    compact_session_with_summarizer, compact_store_with_summarizer,
    compact_store_with_summarizer_and_instructions, create_compaction_summarizer,
    fork_session_from_entry, fork_store_branch_to_new_session, load_session_tree,
    load_store_session_tree, switch_session_leaf, switch_store_leaf,
};
pub use tool_policy::ToolPolicy;
