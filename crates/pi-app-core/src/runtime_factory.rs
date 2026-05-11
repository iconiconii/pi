#![forbid(unsafe_code)]

use pi_agent_runtime::AgentRuntime;
use pi_ai_provider::ProviderClient;
use pi_ai_test_support::EchoProvider;
use pi_ai_types::model::{ModelCapabilities, ModelId, ProviderId, ThinkingLevel};
use pi_app_config::HeadlessSettings;
use pi_auth_config::{EnvProvider, OpenAiAuthFileEntry};
use pi_model_resolver::{ModelResolver, RequiredCapability};
use pi_provider_registry::ProviderRegistry;
use pi_session::SessionStore;
use pi_tools::Tool;

use crate::AppCoreError;

const OPENAI_PROVIDER: &str = "openai";
const MOCK_OPENAI_TEXT_PROVIDER: &str = "openai-text";
const OPENAI_SMOKE_MODEL_ENV: &str = "PI_OPENAI_SMOKE_MODEL";
pub const OPENAI_SETUP_DEFAULT_MODEL: &str = "gpt-5";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoreProviderArg {
    OpenAi,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoreMockArg {
    OpenAiText,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProviderSelection {
    LiveOpenAi { model: String },
    MockOpenAiText,
}

pub struct RuntimeFactoryOptions {
    pub provider: ProviderSelection,
    pub session: SessionStore,
    pub tools: Vec<Box<dyn Tool>>,
    pub thinking_level: ThinkingLevel,
    pub system_prompt: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoreModelCatalogRow {
    pub provider_id: String,
    pub provider_display_name: String,
    pub model_id: String,
    pub model_display_name: String,
}

#[derive(Debug)]
pub struct RuntimeFactory<'env, E>
where
    E: EnvProvider,
{
    env: &'env E,
    openai_auth_file: Option<OpenAiAuthFileEntry>,
    registry: ProviderRegistry,
    resolver: ModelResolver,
}

impl<'env, E> RuntimeFactory<'env, E>
where
    E: EnvProvider,
{
    #[must_use]
    pub fn new(env: &'env E, openai_auth_file: Option<OpenAiAuthFileEntry>) -> Self {
        let registry = ProviderRegistry::builtin();
        let resolver = ModelResolver::new(registry.clone());

        Self {
            env,
            openai_auth_file,
            registry,
            resolver,
        }
    }

    /// Constructs a provider-independent runtime for the selected provider.
    ///
    /// # Errors
    ///
    /// Returns typed errors when the selected live model is missing or unknown,
    /// auth is unavailable, or provider construction fails.
    pub fn create(
        &self,
        options: RuntimeFactoryOptions,
    ) -> Result<AgentRuntime<Box<dyn ProviderClient>>, AppCoreError> {
        match options.provider.clone() {
            ProviderSelection::MockOpenAiText => Ok(mock_openai_text_runtime(options)),
            ProviderSelection::LiveOpenAi { model } => self.live_openai_runtime(model, options),
        }
    }

    fn live_openai_runtime(
        &self,
        model: String,
        options: RuntimeFactoryOptions,
    ) -> Result<AgentRuntime<Box<dyn ProviderClient>>, AppCoreError> {
        if model.trim().is_empty() {
            return Err(AppCoreError::MissingModel);
        }

        let model = model_id(OPENAI_PROVIDER, model);
        let required_capabilities = required_capabilities(&options);
        let resolved = self
            .resolver
            .resolve_for_request(model, required_capabilities)?;
        let provider = self
            .registry
            .openai_client_from_sources(self.env, self.openai_auth_file.clone())?;
        let mut runtime = AgentRuntime::with_api(
            provider,
            options.session,
            resolved.model,
            options.tools,
            OPENAI_PROVIDER,
        );
        runtime.set_thinking_level(options.thinking_level);
        runtime.set_system_prompt(options.system_prompt);

        Ok(runtime)
    }
}

fn required_capabilities(options: &RuntimeFactoryOptions) -> Vec<RequiredCapability> {
    let mut capabilities = Vec::new();

    if !options.tools.is_empty() {
        capabilities.push(RequiredCapability::Tools);
    }

    if options.thinking_level != ThinkingLevel::Off {
        capabilities.push(RequiredCapability::Thinking);
    }

    capabilities
}

/// Selects the runtime provider from explicit options and settings.
///
/// # Errors
///
/// Returns an error for missing model or invalid provider selection.
pub fn select_provider(
    provider: Option<CoreProviderArg>,
    mock: Option<CoreMockArg>,
    model: Option<&str>,
    settings: &HeadlessSettings,
) -> Result<ProviderSelection, AppCoreError> {
    if provider.is_some() && mock.is_some() {
        return Err(AppCoreError::InvalidProviderSelection);
    }

    if let Some(mock) = mock {
        return match mock {
            CoreMockArg::OpenAiText => Ok(ProviderSelection::MockOpenAiText),
        };
    }

    let provider = provider
        .map(provider_arg_name)
        .or(settings.default_provider.as_deref());

    match provider {
        Some(OPENAI_PROVIDER) => explicit_live_openai_selection(model, settings, None),
        Some(_) | None => Err(AppCoreError::InvalidProviderSelection),
    }
}

/// Selects the runtime provider from explicit options, settings, and injected env.
///
/// # Errors
///
/// Returns an error for missing model or invalid provider selection.
pub fn select_provider_from_env(
    provider: Option<CoreProviderArg>,
    mock: Option<CoreMockArg>,
    model: Option<&str>,
    settings: &HeadlessSettings,
    env: &impl EnvProvider,
) -> Result<ProviderSelection, AppCoreError> {
    if provider.is_some() && mock.is_some() {
        return Err(AppCoreError::InvalidProviderSelection);
    }

    if let Some(mock) = mock {
        return match mock {
            CoreMockArg::OpenAiText => Ok(ProviderSelection::MockOpenAiText),
        };
    }

    let provider = provider
        .map(provider_arg_name)
        .or(settings.default_provider.as_deref());

    match provider {
        Some(OPENAI_PROVIDER) => explicit_live_openai_selection_from_env(model, settings, env),
        Some(_) | None => Err(AppCoreError::InvalidProviderSelection),
    }
}

fn explicit_live_openai_selection_from_env(
    model: Option<&str>,
    settings: &HeadlessSettings,
    env: &impl EnvProvider,
) -> Result<ProviderSelection, AppCoreError> {
    if has_explicit_model(model) || has_explicit_model(settings.default_model.as_deref()) {
        return explicit_live_openai_selection(model, settings, None);
    }

    let env_model = env.get(OPENAI_SMOKE_MODEL_ENV);
    explicit_live_openai_selection(model, settings, env_model.as_deref())
}

fn explicit_live_openai_selection(
    model: Option<&str>,
    settings: &HeadlessSettings,
    env_model: Option<&str>,
) -> Result<ProviderSelection, AppCoreError> {
    let model = model
        .filter(|model| !model.trim().is_empty())
        .map(str::to_owned)
        .or_else(|| settings.default_model.clone())
        .or_else(|| env_model.map(str::to_owned))
        .filter(|model| !model.trim().is_empty())
        .ok_or(AppCoreError::MissingModel)?;

    Ok(ProviderSelection::LiveOpenAi { model })
}

fn has_explicit_model(model: Option<&str>) -> bool {
    model.is_some_and(|model| !model.trim().is_empty())
}

const fn provider_arg_name(provider: CoreProviderArg) -> &'static str {
    match provider {
        CoreProviderArg::OpenAi => OPENAI_PROVIDER,
    }
}

#[must_use]
pub fn list_supported_model_rows() -> Vec<CoreModelCatalogRow> {
    let registry = ProviderRegistry::builtin();
    let resolver = ModelResolver::new(registry.clone());

    resolver
        .list_models()
        .into_iter()
        .filter(|entry| is_prompt_capable(entry.capabilities))
        .filter_map(|entry| {
            let provider = registry.get(&entry.model.provider).ok()?;
            Some(CoreModelCatalogRow {
                provider_id: entry.model.provider.0,
                provider_display_name: provider.display_name.clone(),
                model_id: entry.model.id,
                model_display_name: entry.display_name,
            })
        })
        .collect()
}

const fn is_prompt_capable(capabilities: ModelCapabilities) -> bool {
    capabilities.tools
        || capabilities.vision
        || capabilities.thinking.is_some()
        || capabilities.json_output
}

/// Phase 5D prompt capability mirrors `list_supported_model_rows`.
///
/// `ModelCapabilities` does not yet expose an explicit text-generation flag, so
/// prompt-capable means any built-in model with an interactive generation
/// capability and excludes embedding-only models.
#[must_use]
pub fn is_openai_prompt_capable_model(model: &str) -> bool {
    let model = model_id(OPENAI_PROVIDER, model);
    let registry = ProviderRegistry::builtin();
    let resolver = ModelResolver::new(registry);

    resolver
        .resolve_model(model)
        .is_ok_and(|resolved| is_prompt_capable(resolved.capabilities))
}

fn mock_openai_text_runtime(
    options: RuntimeFactoryOptions,
) -> AgentRuntime<Box<dyn ProviderClient>> {
    let provider: Box<dyn ProviderClient> = Box::<EchoProvider>::default();
    let mut runtime = AgentRuntime::with_api(
        provider,
        options.session,
        model_id(MOCK_OPENAI_TEXT_PROVIDER, MOCK_OPENAI_TEXT_PROVIDER),
        options.tools,
        MOCK_OPENAI_TEXT_PROVIDER,
    );
    runtime.set_thinking_level(options.thinking_level);
    runtime.set_system_prompt(options.system_prompt);

    runtime
}

fn model_id(provider: impl Into<String>, id: impl Into<String>) -> ModelId {
    ModelId {
        provider: ProviderId(provider.into()),
        id: id.into(),
    }
}
