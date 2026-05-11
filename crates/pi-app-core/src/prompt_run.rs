#![forbid(unsafe_code)]

use std::{
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

use pi_agent_runtime::AgentRuntime;
use pi_ai_provider::ProviderClient;
use pi_ai_types::model::ThinkingLevel;
use pi_auth_config::EnvProvider;
use pi_session::{ModelChangeEntry, SessionEntry};
use uuid::Uuid;

use crate::{
    AppCoreError, CoreConfig, CoreMockArg, CoreProviderArg, ProviderSelection, RuntimeFactory,
    RuntimeFactoryOptions, SessionSelection, ToolPolicy, context, select_provider_from_env,
    select_session,
    session::CoreSessionGuard,
    system_prompt::{SystemPromptOptions, build_system_prompt},
};

#[derive(Clone)]
pub struct PromptRunOptions {
    pub provider: Option<CoreProviderArg>,
    pub mock: Option<CoreMockArg>,
    pub model: Option<String>,
    pub session_selection: SessionSelection,
    pub no_context_files: bool,
    pub no_tools: bool,
    pub no_builtin_tools: bool,
    pub tool_allowlist: Option<Vec<String>>,
    pub system_prompt: Option<String>,
    pub append_system_prompt: Vec<String>,
    pub thinking_level: ThinkingLevel,
}

pub struct PreparedPromptRun {
    pub runtime: AgentRuntime<Box<dyn ProviderClient>>,
    pub session_path: Option<PathBuf>,
    pub ephemeral: bool,
    pub tool_names: Vec<String>,
    pub system_prompt: String,
    _session_guard: CoreSessionGuard,
}

/// Builds the reusable runtime/session/tool/system-prompt bundle for a prompt-capable app.
///
/// # Errors
///
/// Returns an error when provider/model selection, tools, context loading, session selection, or
/// runtime construction fails.
pub fn prepare_prompt_run(
    config: &CoreConfig,
    options: PromptRunOptions,
    env: &impl EnvProvider,
) -> Result<PreparedPromptRun, AppCoreError> {
    let selection = select_provider_from_env(
        options.provider,
        options.mock,
        options.model.as_deref(),
        &config.settings,
        env,
    )?;
    let policy = ToolPolicy {
        no_tools: options.no_tools,
        no_builtin_tools: options.no_builtin_tools,
        allowlist: options.tool_allowlist,
    };
    let tools = policy.build_tools()?;
    let tool_names = tools
        .iter()
        .map(|tool| tool.name().to_owned())
        .collect::<Vec<_>>();
    let selected_tools = tool_names.iter().map(String::as_str).collect::<Vec<_>>();
    let context_files = context::load_context_files(&config.cwd, !options.no_context_files)?;
    let system_prompt = build_system_prompt(SystemPromptOptions {
        cwd: &config.cwd,
        selected_tools: &selected_tools,
        custom_prompt: options.system_prompt.as_deref(),
        append: &options.append_system_prompt,
        context_files: &context_files,
    });
    let session = select_session(options.session_selection, &config.session_dir, &config.cwd)?;
    let (session_store, session_path, ephemeral, session_guard) = session.into_parts();
    let runtime = runtime_from_selection(
        selection,
        session_store,
        tools,
        options.thinking_level,
        Some(system_prompt.clone()),
        config,
        env,
    )?;

    Ok(PreparedPromptRun {
        runtime,
        session_path,
        ephemeral,
        tool_names,
        system_prompt,
        _session_guard: session_guard,
    })
}

/// Appends a model-change entry to the runtime's active session.
///
/// # Errors
///
/// Returns a session persistence error if the entry cannot be appended.
pub fn append_runtime_model_change<P>(runtime: &mut AgentRuntime<P>) -> Result<(), AppCoreError>
where
    P: ProviderClient,
{
    let model = runtime.model().clone();
    let parent_id = runtime.session().last_entry_id().map(str::to_owned);
    runtime
        .session_mut()
        .append(SessionEntry::ModelChange(ModelChangeEntry {
            id: format!("entry-{}", Uuid::new_v4()),
            parent_id,
            timestamp: timestamp(),
            provider: model.provider.0,
            model_id: model.id,
        }))?;

    Ok(())
}

fn runtime_from_selection(
    selection: ProviderSelection,
    session: pi_session::SessionStore,
    tools: Vec<Box<dyn pi_tools::Tool>>,
    thinking_level: ThinkingLevel,
    system_prompt: Option<String>,
    config: &CoreConfig,
    env: &impl EnvProvider,
) -> Result<AgentRuntime<Box<dyn ProviderClient>>, AppCoreError> {
    RuntimeFactory::new(env, config.openai_auth_file.clone()).create(RuntimeFactoryOptions {
        provider: selection,
        session,
        tools,
        thinking_level,
        system_prompt,
    })
}

fn timestamp() -> String {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    u64::try_from(millis).unwrap_or(u64::MAX).to_string()
}
