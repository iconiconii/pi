#![forbid(unsafe_code)]

use pi_ai_types::model::{ModelId, ProviderId};
use pi_app_config::{AuthFile, SettingsFile};
use pi_auth_config::EnvProvider;
use pi_model_resolver::ModelResolver;
use pi_provider_registry::ProviderRegistry;

use crate::runtime_factory::{
    OPENAI_SETUP_DEFAULT_MODEL, is_openai_prompt_capable_model, list_supported_model_rows,
};
use crate::{AppCoreError, CoreConfig};

const OPENAI_PROVIDER: &str = "openai";
const OPENAI_API_KEY: &str = "OPENAI_API_KEY";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoreAuthSource {
    Environment,
    AuthFile,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoreAuthKind {
    ApiKey,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoreProviderSetupRow {
    pub provider_id: String,
    pub provider_display_name: String,
    pub auth_kind: CoreAuthKind,
    pub selected_auth_source: Option<CoreAuthSource>,
    pub stored_auth_present: bool,
    pub env_auth_present: bool,
    pub default_model_id: Option<String>,
    pub prompt_model_count: usize,
}

/// Lists setup metadata for Rust-supported providers.
///
/// # Errors
///
/// Currently infallible, but returns `Result` for a stable core API shape as
/// setup grows to support providers with fallible metadata.
pub fn list_provider_setup_rows(
    config: &CoreConfig,
    env: &impl EnvProvider,
) -> Result<Vec<CoreProviderSetupRow>, AppCoreError> {
    let prompt_rows: Vec<_> = list_supported_model_rows()
        .into_iter()
        .filter(|row| row.provider_id == OPENAI_PROVIDER)
        .collect();
    let prompt_model_count = prompt_rows.len();
    let provider_display_name = prompt_rows.first().map_or_else(
        || "OpenAI".to_owned(),
        |row| row.provider_display_name.clone(),
    );
    let stored_auth_present = config.openai_auth_file.is_some();
    let env_auth_present = env_auth_present(env);
    let selected_auth_source = if env_auth_present {
        Some(CoreAuthSource::Environment)
    } else if stored_auth_present {
        Some(CoreAuthSource::AuthFile)
    } else {
        None
    };

    Ok(vec![CoreProviderSetupRow {
        provider_id: OPENAI_PROVIDER.to_owned(),
        provider_display_name,
        auth_kind: CoreAuthKind::ApiKey,
        selected_auth_source,
        stored_auth_present,
        env_auth_present,
        default_model_id: setup_default_model_id(config),
        prompt_model_count,
    }])
}

/// Saves an API key for a supported provider and ensures default model settings
/// are usable for prompting.
///
/// # Errors
///
/// Returns a typed error for unsupported providers, empty keys, unavailable
/// setup defaults, or config write failures.
pub fn save_provider_api_key(
    config: &CoreConfig,
    provider_id: &str,
    api_key: &str,
) -> Result<(), AppCoreError> {
    ensure_openai_provider(provider_id)?;
    if api_key.trim().is_empty() {
        return Err(AppCoreError::EmptyApiKey);
    }

    let default_model = valid_configured_openai_default_model(config)
        .map(str::to_owned)
        .or_else(|| {
            is_openai_prompt_capable_model(OPENAI_SETUP_DEFAULT_MODEL)
                .then(|| OPENAI_SETUP_DEFAULT_MODEL.to_owned())
        })
        .ok_or_else(|| AppCoreError::DefaultModelUnavailable {
            provider: OPENAI_PROVIDER.to_owned(),
            model: OPENAI_SETUP_DEFAULT_MODEL.to_owned(),
        })?;

    SettingsFile::update_defaults(
        config.paths.settings_path(),
        Some(OPENAI_PROVIDER),
        Some(&default_model),
    )?;
    AuthFile::save_openai_api_key(config.paths.auth_path(), api_key, None)?;
    Ok(())
}

/// Removes stored provider auth while preserving settings.
///
/// # Errors
///
/// Returns a typed error for unsupported providers or config write failures.
pub fn logout_provider(config: &CoreConfig, provider_id: &str) -> Result<(), AppCoreError> {
    ensure_openai_provider(provider_id)?;
    AuthFile::remove_openai(config.paths.auth_path())?;
    Ok(())
}

/// Persists a validated default provider/model pair.
///
/// # Errors
///
/// Returns a typed error for unsupported providers, resolver errors for invalid
/// model selections, or config write failures.
pub fn persist_default_model_for_provider(
    config: &CoreConfig,
    provider_id: &str,
    model_id: &str,
) -> Result<(), AppCoreError> {
    ensure_openai_provider(provider_id)?;
    validate_prompt_model(provider_id, model_id)?;
    SettingsFile::update_defaults(
        config.paths.settings_path(),
        Some(provider_id),
        Some(model_id),
    )?;
    Ok(())
}

fn setup_default_model_id(config: &CoreConfig) -> Option<String> {
    valid_configured_openai_default_model(config)
        .or_else(|| {
            is_openai_prompt_capable_model(OPENAI_SETUP_DEFAULT_MODEL)
                .then_some(OPENAI_SETUP_DEFAULT_MODEL)
        })
        .map(str::to_owned)
}

fn valid_configured_openai_default_model(config: &CoreConfig) -> Option<&str> {
    if config.settings.default_provider.as_deref() != Some(OPENAI_PROVIDER) {
        return None;
    }

    config
        .settings
        .default_model
        .as_deref()
        .filter(|model| is_openai_prompt_capable_model(model))
}

fn validate_prompt_model(provider_id: &str, model_id: &str) -> Result<(), AppCoreError> {
    let model_resolver = ModelResolver::new(ProviderRegistry::builtin());
    let resolved_model = model_resolver.resolve_model(ModelId {
        provider: ProviderId(provider_id.to_owned()),
        id: model_id.to_owned(),
    })?;

    if !is_openai_prompt_capable_model(&resolved_model.model.id) {
        return Err(AppCoreError::ModelNotPromptCapable {
            provider: provider_id.to_owned(),
            model: model_id.to_owned(),
        });
    }

    Ok(())
}

fn ensure_openai_provider(provider_id: &str) -> Result<(), AppCoreError> {
    if provider_id == OPENAI_PROVIDER {
        return Ok(());
    }

    Err(AppCoreError::UnsupportedProviderSetup {
        provider: provider_id.to_owned(),
    })
}

fn env_auth_present(env: &impl EnvProvider) -> bool {
    env.get(OPENAI_API_KEY)
        .is_some_and(|value| !value.trim().is_empty())
}
