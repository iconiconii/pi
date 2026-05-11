use std::path::PathBuf;

use pi_app_config::{AgentPaths, AuthFile, AuthFileCredential, PathEnv, SettingsFile};
use pi_auth_config::EnvProvider;
use serde_json::json;
use url::Url;

use crate::{HeadlessError, HeadlessWriter};

const OPENAI_API_KEY: &str = "OPENAI_API_KEY";
const OPENAI_BASE_URL: &str = "OPENAI_BASE_URL";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigDiagnostics {
    pub agent_dir: PathBuf,
    pub settings_path: PathBuf,
    pub auth_path: PathBuf,
    pub session_dir: PathBuf,
    pub cwd: PathBuf,
    pub provider: Option<String>,
    pub model: Option<String>,
    pub openai_auth: AuthDiagnostic,
    pub openai_base_url: BaseUrlDiagnostic,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthDiagnostic {
    pub present: bool,
    pub selected_source: Option<AuthDiagnosticSource>,
    pub detected_sources: Vec<AuthDiagnosticSource>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BaseUrlDiagnostic {
    pub status: BaseUrlStatus,
    pub selected_source: Option<AuthDiagnosticSource>,
    pub detected_sources: Vec<AuthDiagnosticSource>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthDiagnosticSource {
    Environment,
    AuthFile,
}

impl AuthDiagnosticSource {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Environment => "environment",
            Self::AuthFile => "auth_file",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BaseUrlStatus {
    Absent,
    Present,
    Invalid,
}

impl BaseUrlStatus {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Absent => "absent",
            Self::Present => "present",
            Self::Invalid => "invalid",
        }
    }
}

pub struct ConfigDiagnosticsOptions<'a, E>
where
    E: EnvProvider,
{
    pub cwd: PathBuf,
    pub path_env: &'a PathEnv,
    pub auth_env: &'a E,
}

/// Collects local config and auth diagnostics without constructing a provider.
///
/// # Errors
///
/// Returns an error when paths, settings, or auth files cannot be loaded.
pub fn collect_config_diagnostics<E>(
    options: ConfigDiagnosticsOptions<'_, E>,
) -> Result<ConfigDiagnostics, HeadlessError>
where
    E: EnvProvider,
{
    let paths = AgentPaths::from_env(options.path_env).map_err(|error| app_config_error(&error))?;
    let settings_file = SettingsFile::load_with_env(paths.settings_path(), options.path_env)
        .map_err(|error| app_config_error(&error))?;
    let auth_file = AuthFile::load(paths.auth_path()).map_err(|error| app_config_error(&error))?;
    let openai_file_entry = auth_file
        .openai()
        .map(|AuthFileCredential::ApiKey(entry)| entry.clone());
    let session_dir = settings_file
        .headless
        .session_dir
        .clone()
        .unwrap_or_else(|| paths.sessions_dir().to_path_buf());

    Ok(ConfigDiagnostics {
        agent_dir: paths.agent_dir().to_path_buf(),
        settings_path: paths.settings_path().to_path_buf(),
        auth_path: paths.auth_path().to_path_buf(),
        session_dir,
        cwd: options.cwd,
        provider: settings_file.headless.default_provider,
        model: settings_file.headless.default_model,
        openai_auth: auth_diagnostic(options.auth_env, openai_file_entry.as_ref()),
        openai_base_url: base_url_diagnostic(options.auth_env, openai_file_entry.as_ref()),
    })
}

/// Writes human-readable config diagnostics.
///
/// # Errors
///
/// Returns an error when stdout cannot be written.
pub fn write_config_check_text(
    writer: &mut impl HeadlessWriter,
    diagnostics: &ConfigDiagnostics,
) -> Result<(), HeadlessError> {
    let output = format!(
        concat!(
            "Agent dir: {}\n",
            "Settings path: {}\n",
            "Auth path: {}\n",
            "Session dir: {}\n",
            "Cwd: {}\n",
            "Provider: {}\n",
            "Model: {}\n",
            "OpenAI auth: {}{}\n",
            "OpenAI base URL: {}{}\n",
        ),
        diagnostics.agent_dir.display(),
        diagnostics.settings_path.display(),
        diagnostics.auth_path.display(),
        diagnostics.session_dir.display(),
        diagnostics.cwd.display(),
        diagnostics.provider.as_deref().unwrap_or("unset"),
        diagnostics.model.as_deref().unwrap_or("unset"),
        if diagnostics.openai_auth.present {
            "present"
        } else {
            "missing"
        },
        source_suffix(diagnostics.openai_auth.selected_source),
        diagnostics.openai_base_url.status.as_str(),
        source_suffix(diagnostics.openai_base_url.selected_source),
    );

    writer.stdout(output.as_bytes())?;
    Ok(())
}

/// Writes machine-readable config diagnostics.
///
/// # Errors
///
/// Returns an error when JSON serialization fails or stdout cannot be written.
pub fn write_config_check_json(
    writer: &mut impl HeadlessWriter,
    diagnostics: &ConfigDiagnostics,
) -> Result<(), HeadlessError> {
    let mut line = serde_json::to_vec(&json!({
        "type": "config_check",
        "agentDir": diagnostics.agent_dir,
        "settingsPath": diagnostics.settings_path,
        "authPath": diagnostics.auth_path,
        "sessionDir": diagnostics.session_dir,
        "cwd": diagnostics.cwd,
        "provider": diagnostics.provider,
        "model": diagnostics.model,
        "openaiAuth": {
            "present": diagnostics.openai_auth.present,
            "selectedSource": diagnostics.openai_auth.selected_source.map(AuthDiagnosticSource::as_str),
            "detectedSources": diagnostics.openai_auth.detected_sources.iter().map(|source| source.as_str()).collect::<Vec<_>>(),
        },
        "openaiBaseUrl": {
            "status": diagnostics.openai_base_url.status.as_str(),
            "selectedSource": diagnostics.openai_base_url.selected_source.map(AuthDiagnosticSource::as_str),
            "detectedSources": diagnostics.openai_base_url.detected_sources.iter().map(|source| source.as_str()).collect::<Vec<_>>(),
        },
    }))?;
    line.push(b'\n');
    writer.stdout(&line)?;
    Ok(())
}

fn auth_diagnostic(
    env: &impl EnvProvider,
    file: Option<&pi_auth_config::OpenAiAuthFileEntry>,
) -> AuthDiagnostic {
    let has_env = env_value_present(env, OPENAI_API_KEY);
    let has_file = file.is_some();
    let detected_sources = ordered_sources(has_env, has_file);
    let selected_source = if has_env {
        Some(AuthDiagnosticSource::Environment)
    } else if has_file {
        Some(AuthDiagnosticSource::AuthFile)
    } else {
        None
    };

    AuthDiagnostic {
        present: selected_source.is_some(),
        selected_source,
        detected_sources,
    }
}

fn base_url_diagnostic(
    env: &impl EnvProvider,
    file: Option<&pi_auth_config::OpenAiAuthFileEntry>,
) -> BaseUrlDiagnostic {
    let env_base_url = env
        .get(OPENAI_BASE_URL)
        .filter(|value| !value.trim().is_empty());
    let has_env = env_base_url.is_some();
    let has_file = file.and_then(|file| file.base_url.as_ref()).is_some();
    let selected_source = if has_env {
        Some(AuthDiagnosticSource::Environment)
    } else if has_file {
        Some(AuthDiagnosticSource::AuthFile)
    } else {
        None
    };
    let status = match env_base_url {
        Some(value) if Url::parse(&value).is_err() => BaseUrlStatus::Invalid,
        Some(_) => BaseUrlStatus::Present,
        None if has_file => BaseUrlStatus::Present,
        None => BaseUrlStatus::Absent,
    };

    BaseUrlDiagnostic {
        status,
        selected_source,
        detected_sources: ordered_sources(has_env, has_file),
    }
}

fn env_value_present(env: &impl EnvProvider, name: &str) -> bool {
    env.get(name).is_some_and(|value| !value.trim().is_empty())
}

fn ordered_sources(has_env: bool, has_file: bool) -> Vec<AuthDiagnosticSource> {
    let mut sources = Vec::new();
    if has_env {
        sources.push(AuthDiagnosticSource::Environment);
    }
    if has_file {
        sources.push(AuthDiagnosticSource::AuthFile);
    }
    sources
}

fn source_suffix(source: Option<AuthDiagnosticSource>) -> String {
    source.map_or_else(String::new, |source| format!(" ({})", source.as_str()))
}

fn app_config_error(error: &pi_app_config::AppConfigError) -> HeadlessError {
    HeadlessError::Io(std::io::Error::other(error.to_string()))
}
