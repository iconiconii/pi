#![forbid(unsafe_code)]

use std::path::PathBuf;

use pi_app_config::{AgentPaths, AuthFile, HeadlessSettings, PathEnv, SettingsFile};
use pi_auth_config::OpenAiAuthFileEntry;

use crate::AppCoreError;

#[derive(Debug, Clone)]
pub struct CoreConfigOptions {
    pub cwd: Option<PathBuf>,
    pub session_dir: Option<PathBuf>,
    pub path_env: PathEnv,
}

#[derive(Debug, Clone)]
pub struct CoreConfig {
    pub cwd: PathBuf,
    pub paths: AgentPaths,
    pub settings: HeadlessSettings,
    pub session_dir: PathBuf,
    pub openai_auth_file: Option<OpenAiAuthFileEntry>,
}

impl CoreConfig {
    /// Loads shared application config for headless and TUI entry points.
    ///
    /// # Errors
    ///
    /// Returns an error when cwd resolution, app path loading, settings loading, or auth loading
    /// fails.
    pub fn load(options: CoreConfigOptions) -> Result<Self, AppCoreError> {
        let cwd = resolve_cwd(options.cwd.as_ref())?;
        let paths = AgentPaths::from_env(&options.path_env)?;
        let settings_file = SettingsFile::load_with_env(paths.settings_path(), &options.path_env)?;
        let auth_file = AuthFile::load(paths.auth_path())?;
        let settings = settings_file.headless;
        let session_dir = options
            .session_dir
            .or_else(|| settings.session_dir.clone())
            .unwrap_or_else(|| paths.sessions_dir().to_path_buf());

        Ok(Self {
            cwd,
            paths,
            settings,
            session_dir,
            openai_auth_file: auth_file.into_openai(),
        })
    }
}

fn resolve_cwd(path: Option<&PathBuf>) -> Result<PathBuf, AppCoreError> {
    let cwd = match path {
        Some(path) if path.is_absolute() => path.clone(),
        Some(path) => std::env::current_dir()?.join(path),
        None => std::env::current_dir()?,
    };

    Ok(cwd.canonicalize()?)
}
