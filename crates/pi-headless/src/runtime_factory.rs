use pi_agent_runtime::AgentRuntime;
use pi_ai_provider::ProviderClient;
use pi_ai_test_support::EchoProvider;
use pi_ai_types::model::{ModelId, ProviderId, ThinkingLevel};
use pi_app_config::HeadlessSettings;
use pi_auth_config::{EnvProvider, OpenAiAuthFileEntry};
use pi_model_resolver::{ModelResolver, RequiredCapability};
use pi_provider_registry::ProviderRegistry;
use pi_session::SessionStore;
use pi_tools::Tool;

use crate::{HeadlessError, MockArg, ProviderArg};

const OPENAI_PROVIDER: &str = "openai";
const MOCK_OPENAI_TEXT_PROVIDER: &str = "openai-text";
const OPENAI_SMOKE_MODEL_ENV: &str = "PI_OPENAI_SMOKE_MODEL";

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
    /// Returns typed headless errors when the selected live model is missing or
    /// unknown, auth is unavailable, or provider construction fails.
    pub fn create(
        &self,
        options: RuntimeFactoryOptions,
    ) -> Result<AgentRuntime<Box<dyn ProviderClient>>, HeadlessError> {
        match options.provider.clone() {
            ProviderSelection::MockOpenAiText => Ok(mock_openai_text_runtime(options)),
            ProviderSelection::LiveOpenAi { model } => self.live_openai_runtime(model, options),
        }
    }

    fn live_openai_runtime(
        &self,
        model: String,
        options: RuntimeFactoryOptions,
    ) -> Result<AgentRuntime<Box<dyn ProviderClient>>, HeadlessError> {
        if model.trim().is_empty() {
            return Err(HeadlessError::MissingModel);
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

/// Selects the runtime provider from CLI args and settings.
///
/// CLI provider/mock selection wins over settings provider. CLI model wins over
/// settings `defaultModel`; a settings model still counts as explicit user
/// configuration. This helper does not read env-backed model configuration.
///
/// # Errors
///
/// Returns [`HeadlessError::MissingModel`] for a live provider without any CLI
/// or settings model, and [`HeadlessError::InvalidProviderSelection`] for
/// conflicting or unknown provider selection.
pub fn select_provider(
    cli_provider: Option<ProviderArg>,
    cli_mock: Option<MockArg>,
    cli_model: Option<&str>,
    settings: &HeadlessSettings,
) -> Result<ProviderSelection, HeadlessError> {
    if cli_provider.is_some() && cli_mock.is_some() {
        return Err(HeadlessError::InvalidProviderSelection);
    }

    if let Some(mock) = cli_mock {
        return match mock {
            MockArg::OpenAiText => Ok(ProviderSelection::MockOpenAiText),
        };
    }

    let provider = cli_provider
        .map(provider_arg_name)
        .or(settings.default_provider.as_deref());

    match provider {
        Some(OPENAI_PROVIDER) => explicit_live_openai_selection(cli_model, settings, None),
        Some(_) | None => Err(HeadlessError::InvalidProviderSelection),
    }
}

/// Selects the runtime provider from CLI args, settings, and injected env.
///
/// CLI model wins over settings `defaultModel`, which wins over
/// `PI_OPENAI_SMOKE_MODEL`. Settings and env models both count as explicit user
/// configuration; no hidden live default is supplied.
///
/// # Errors
///
/// Returns [`HeadlessError::MissingModel`] for a live provider without any CLI,
/// settings, or env model, and [`HeadlessError::InvalidProviderSelection`] for
/// conflicting or unknown provider selection.
pub fn select_provider_from_env(
    cli_provider: Option<ProviderArg>,
    cli_mock: Option<MockArg>,
    cli_model: Option<&str>,
    settings: &HeadlessSettings,
    env: &impl EnvProvider,
) -> Result<ProviderSelection, HeadlessError> {
    if cli_provider.is_some() && cli_mock.is_some() {
        return Err(HeadlessError::InvalidProviderSelection);
    }

    if let Some(mock) = cli_mock {
        return match mock {
            MockArg::OpenAiText => Ok(ProviderSelection::MockOpenAiText),
        };
    }

    let provider = cli_provider
        .map(provider_arg_name)
        .or(settings.default_provider.as_deref());

    match provider {
        Some(OPENAI_PROVIDER) => explicit_live_openai_selection_from_env(cli_model, settings, env),
        Some(_) | None => Err(HeadlessError::InvalidProviderSelection),
    }
}

fn explicit_live_openai_selection_from_env(
    cli_model: Option<&str>,
    settings: &HeadlessSettings,
    env: &impl EnvProvider,
) -> Result<ProviderSelection, HeadlessError> {
    if has_explicit_model(cli_model) || has_explicit_model(settings.default_model.as_deref()) {
        return explicit_live_openai_selection(cli_model, settings, None);
    }

    let env_model = env.get(OPENAI_SMOKE_MODEL_ENV);
    explicit_live_openai_selection(cli_model, settings, env_model.as_deref())
}

fn explicit_live_openai_selection(
    cli_model: Option<&str>,
    settings: &HeadlessSettings,
    env_model: Option<&str>,
) -> Result<ProviderSelection, HeadlessError> {
    let model = cli_model
        .filter(|model| !model.trim().is_empty())
        .map(str::to_owned)
        .or_else(|| settings.default_model.clone())
        .or_else(|| env_model.map(str::to_owned))
        .filter(|model| !model.trim().is_empty())
        .ok_or(HeadlessError::MissingModel)?;

    Ok(ProviderSelection::LiveOpenAi { model })
}

fn has_explicit_model(model: Option<&str>) -> bool {
    model.is_some_and(|model| !model.trim().is_empty())
}

const fn provider_arg_name(provider: ProviderArg) -> &'static str {
    match provider {
        ProviderArg::OpenAi => OPENAI_PROVIDER,
    }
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
