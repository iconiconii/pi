#![forbid(unsafe_code)]

use std::{
    fs,
    path::{Path, PathBuf},
};

use pi_ai_types::runtime::RuntimeEvent;
use pi_app_config::{AuthFile, SettingsFile};
use pi_app_core::{
    AppCoreError, CompactionSettings, CompactionSummarizer, CoreConfig, CoreProviderArg,
    CoreSessionTreeRow, PromptRunOptions, SessionSelection, SessionTreeMode,
    append_runtime_model_change, append_store_session_name,
    compact_store_with_summarizer_and_instructions, create_compaction_summarizer,
    fork_store_branch_to_new_session, list_core_sessions, list_provider_setup_rows,
    list_supported_model_rows, load_store_session_tree, logout_provider,
    persist_default_model_for_provider, prepare_prompt_run, save_provider_api_key,
    switch_store_leaf,
};
use pi_auth_config::EnvProvider;
use pi_session::SessionTreeEntryType;
use tokio::sync::mpsc::UnboundedSender;

use crate::{
    TuiError,
    app::{AppCommand, SelectorItem, TuiApp},
    auth_setup::AuthProviderRow,
    keymap::TuiAction,
    runtime_task::{RuntimeController, RuntimeTaskMessage},
    slash::SlashCommand,
    transcript::Transcript,
    tree_view::TreeSelectorRow,
};

pub trait TuiRuntimeDriver {
    fn submit_prompt(&mut self, prompt: String);
    fn abort(&mut self);
}

pub struct TuiCoreOptions {
    pub config: CoreConfig,
    pub prompt_options: PromptRunOptions,
}

pub struct TuiSession {
    app: TuiApp,
    runtime: RuntimeController,
    config: CoreConfig,
    prompt_options: PromptRunOptions,
    prompt_block: Option<PromptBlock>,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
enum PromptBlock {
    MissingOpenAiAuth,
}

impl PromptBlock {
    const fn error(self) -> TuiError {
        match self {
            Self::MissingOpenAiAuth => TuiError::MissingOpenAiAuthForPrompt,
        }
    }
}

impl TuiSession {
    /// Starts a TUI session over the shared app-core runtime preparation path.
    ///
    /// # Errors
    ///
    /// Returns config, provider, session, or runtime preparation errors.
    pub fn start(options: TuiCoreOptions, env: &impl EnvProvider) -> Result<Self, TuiError> {
        let prepared = prepare_prompt_run(&options.config, options.prompt_options.clone(), env)?;
        let model = prepared.runtime.model().clone();
        let transcript = transcript_for_prepared_session(&prepared.runtime)?;
        let mut app = TuiApp::new(model.provider.0, model.id);
        app.replace_transcript(transcript);
        let prompt_options = prompt_options_for_prepared_session(
            options.prompt_options,
            prepared.session_path.as_deref(),
        );

        Ok(Self {
            app,
            runtime: RuntimeController::new(prepared.runtime),
            config: options.config,
            prompt_options,
            prompt_block: None,
        })
    }

    #[must_use]
    pub const fn app(&self) -> &TuiApp {
        &self.app
    }

    pub fn app_mut(&mut self) -> &mut TuiApp {
        &mut self.app
    }

    #[must_use]
    pub fn is_running(&self) -> bool {
        self.runtime.is_running()
    }

    /// Submits a prompt to a spawned runtime task, streaming events back through `tx`.
    ///
    /// Returns immediately without awaiting runtime completion.
    ///
    /// # Errors
    ///
    /// Returns `TuiError::BusyPrompt` when a prompt is already in flight.
    /// On error the transcript and input are left unchanged.
    pub fn submit_prompt(
        &mut self,
        prompt: String,
        tx: UnboundedSender<RuntimeTaskMessage>,
    ) -> Result<(), TuiError> {
        if let Some(block) = self.prompt_block {
            return Err(block.error());
        }

        self.runtime.submit_prompt(prompt.clone(), tx)?;
        self.app.begin_prompt(prompt);
        Ok(())
    }

    /// Submits the current input as either a slash command or prompt.
    ///
    /// # Errors
    ///
    /// Returns slash parsing errors, busy/runtime errors, or command-specific core errors.
    pub fn submit_input(
        &mut self,
        tx: UnboundedSender<RuntimeTaskMessage>,
        env: &impl EnvProvider,
    ) -> Result<(), TuiError> {
        let prompt = self.app.input().text().to_owned();
        if prompt.is_empty() {
            return Ok(());
        }

        match crate::slash::parse_prompt_input(&prompt)? {
            None => self.submit_prompt(prompt, tx)?,
            Some(command) => self.handle_slash_command(command, tx, env)?,
        }

        self.app.input_mut().clear();
        Ok(())
    }

    /// Applies a streaming runtime message to TUI state and restores runtime ownership on finish.
    pub fn handle_runtime_message(&mut self, message: RuntimeTaskMessage) {
        match message {
            RuntimeTaskMessage::Event(event) => {
                self.app.apply_runtime_event(event);
            }
            RuntimeTaskMessage::Finished { runtime, result } => {
                self.runtime.finish(runtime);
                if let Err(error) = result {
                    self.app.fail_prompt(error.to_string());
                } else {
                    self.app.complete_prompt();
                }
            }
            RuntimeTaskMessage::CompactionFinished { runtime, result } => {
                self.runtime.finish(runtime);
                if let Err(error) = result {
                    self.app.fail_compaction(error.to_string());
                } else {
                    self.app.complete_compaction();
                }
            }
            RuntimeTaskMessage::Crashed { message } => {
                self.runtime.mark_crashed(message.clone());
                self.app.fail_prompt(message);
            }
        }
    }

    pub fn abort(&mut self) {
        self.runtime.abort();
        self.app_mut().apply_action(TuiAction::AbortPrompt);
    }

    /// Opens the saved-session selector overlay.
    ///
    /// # Errors
    ///
    /// Returns an error when the configured session directory cannot be read.
    pub fn open_session_selector(&mut self) -> Result<(), TuiError> {
        let rows = list_core_sessions(&self.config.session_dir)?
            .into_iter()
            .map(|session| {
                let name = session.name.as_deref().unwrap_or("(unnamed)");
                let path = session.path.to_string_lossy();
                SelectorItem::new(
                    path.as_ref(),
                    format!(
                        "{}  {}  {} messages  {}  {}",
                        session.id, name, session.message_count, session.cwd, path
                    ),
                )
            })
            .collect::<Vec<_>>();

        self.app.open_session_selector(rows);
        Ok(())
    }

    /// Opens the session tree selector for switching or forking.
    ///
    /// # Errors
    ///
    /// Returns an error when the runtime is busy/lost or the session tree cannot be built.
    pub fn open_tree_selector(&mut self, mode: SessionTreeMode) -> Result<(), TuiError> {
        let rows = self.runtime.try_with_idle_runtime(|runtime| {
            let rows = load_store_session_tree(runtime.session())?;
            Ok(tree_selector_rows(rows))
        })?;
        self.app.open_tree_selector(mode, rows);
        Ok(())
    }

    /// Switches the active in-memory tree leaf and refreshes the transcript.
    ///
    /// # Errors
    ///
    /// Returns an error when the runtime is busy/lost, the leaf is unknown, or transcript
    /// hydration fails.
    pub fn switch_tree_entry(&mut self, entry_id: impl AsRef<str>) -> Result<(), TuiError> {
        self.runtime.try_with_idle_runtime_mut(|runtime| {
            switch_store_leaf(runtime.session_mut(), entry_id.as_ref())?;
            Ok(())
        })?;
        let transcript = self
            .runtime
            .try_with_idle_runtime(transcript_for_prepared_session)?;
        self.app.replace_transcript(transcript);
        let _ = self.app.close_tree_selector();
        Ok(())
    }

    /// Forks the selected tree entry into a new saved session and opens it.
    ///
    /// # Errors
    ///
    /// Returns an error when the runtime is busy/lost, the current session has no saved path,
    /// the selected branch cannot be cloned, or the forked runtime cannot be prepared.
    pub fn fork_tree_entry(
        &mut self,
        entry_id: impl AsRef<str>,
        env: &impl EnvProvider,
    ) -> Result<(), TuiError> {
        self.runtime.ensure_idle()?;
        let source_path = current_session_path(&self.prompt_options)?;
        let fork_path = self.runtime.try_with_idle_runtime(|runtime| {
            Ok(fork_store_branch_to_new_session(
                &self.config,
                runtime.session(),
                &source_path,
                entry_id.as_ref(),
            )?)
        })?;
        let prompt_options = PromptRunOptions {
            session_selection: SessionSelection::Open(fork_path.to_string_lossy().into_owned()),
            ..self.prompt_options.clone()
        };
        let prepared = match prepare_prompt_run(&self.config, prompt_options.clone(), env) {
            Ok(prepared) => prepared,
            Err(error) => {
                let _ = fs::remove_file(&fork_path);
                return Err(error.into());
            }
        };
        let model = prepared.runtime.model().clone();
        let transcript = transcript_for_prepared_session(&prepared.runtime)?;
        let prompt_options =
            prompt_options_for_prepared_session(prompt_options, prepared.session_path.as_deref());

        self.runtime.replace_idle(prepared.runtime)?;
        self.prompt_options = prompt_options;
        self.prompt_block = None;
        self.app.set_model(model.provider.0, model.id);
        self.app.replace_transcript(transcript);
        let _ = self.app.close_selector();
        let _ = self.app.close_tree_selector();
        Ok(())
    }

    /// Appends a session display name entry.
    ///
    /// # Errors
    ///
    /// Returns an error when the runtime is busy/lost or the name cannot be persisted.
    pub fn name_session(&mut self, name: impl Into<String>) -> Result<(), TuiError> {
        let name = name.into();
        self.runtime.try_with_idle_runtime_mut(|runtime| {
            append_store_session_name(runtime.session_mut(), &name)?;
            Ok(())
        })
    }

    /// Starts provider-backed manual compaction in the background.
    ///
    /// # Errors
    ///
    /// Returns provider setup errors, busy/runtime errors, or compaction task startup errors.
    pub fn submit_compaction(
        &mut self,
        tx: UnboundedSender<RuntimeTaskMessage>,
        instructions: Option<String>,
        env: &impl EnvProvider,
    ) -> Result<(), TuiError> {
        let summarizer = create_compaction_summarizer(&self.config, &self.prompt_options, env)?;
        self.submit_compaction_with_instructions_and_summarizer(tx, instructions, summarizer)
    }

    /// Starts manual compaction with an injected summarizer.
    ///
    /// # Errors
    ///
    /// Returns `TuiError::BusyPrompt` if runtime work is already in flight, or runtime-lost
    /// errors if the controller cannot provide an idle runtime.
    pub fn submit_compaction_with_summarizer<S>(
        &mut self,
        tx: UnboundedSender<RuntimeTaskMessage>,
        summarizer: S,
    ) -> Result<(), TuiError>
    where
        S: CompactionSummarizer + Send + 'static,
    {
        self.submit_compaction_with_instructions_and_summarizer(tx, None, summarizer)
    }

    /// Starts manual compaction with optional instructions and an injected summarizer.
    ///
    /// # Errors
    ///
    /// Returns `TuiError::BusyPrompt` if runtime work is already in flight, or runtime-lost
    /// errors if the controller cannot provide an idle runtime.
    pub fn submit_compaction_with_instructions_and_summarizer<S>(
        &mut self,
        tx: UnboundedSender<RuntimeTaskMessage>,
        instructions: Option<String>,
        mut summarizer: S,
    ) -> Result<(), TuiError>
    where
        S: CompactionSummarizer + Send + 'static,
    {
        let settings = compaction_settings(&self.config);
        self.runtime
            .start_compaction(tx, move |mut runtime, mut abort| async move {
                let result = tokio::select! {
                    () = abort.cancelled() => Err(TuiError::CompactionAborted),
                    result = compact_store_with_summarizer_and_instructions(
                        runtime.session_mut(),
                        settings,
                        instructions,
                        &mut summarizer,
                    ) => result.map_err(TuiError::from),
                };
                (runtime, result)
            })?;
        self.app.begin_compaction();
        Ok(())
    }

    /// Starts a new saved session and swaps the idle runtime to it.
    ///
    /// # Errors
    ///
    /// Returns busy/runtime errors or core preparation errors for the new session.
    pub fn start_new_session(&mut self, env: &impl EnvProvider) -> Result<(), TuiError> {
        self.runtime.ensure_idle()?;
        let prompt_options = PromptRunOptions {
            session_selection: SessionSelection::New,
            ..self.prompt_options.clone()
        };
        let prepared = prepare_prompt_run(&self.config, prompt_options.clone(), env)?;
        let model = prepared.runtime.model().clone();
        let prompt_options =
            prompt_options_for_prepared_session(prompt_options, prepared.session_path.as_deref());

        self.runtime.replace_idle(prepared.runtime)?;
        self.prompt_options = prompt_options;
        self.prompt_block = None;
        self.app.set_model(model.provider.0, model.id);
        self.app.replace_transcript(Transcript::default());
        let _ = self.app.close_selector();
        let _ = self.app.close_tree_selector();
        Ok(())
    }

    /// Opens the supported model selector overlay.
    ///
    /// # Errors
    ///
    /// Returns a typed guidance error when no `OpenAI` auth source is configured.
    pub fn open_model_selector(&mut self, env: &impl EnvProvider) -> Result<(), TuiError> {
        if !self.has_openai_auth(env)? {
            return Err(TuiError::MissingOpenAiAuthForModelSelection);
        }

        let rows = list_supported_model_rows()
            .into_iter()
            .map(|model| {
                SelectorItem::new(
                    format!("{}/{}", model.provider_id, model.model_id),
                    format!(
                        "{}  {}  {}  {}",
                        model.provider_display_name,
                        model.provider_id,
                        model.model_id,
                        model.model_display_name,
                    ),
                )
            })
            .collect::<Vec<_>>();

        self.app.open_model_selector(rows);
        Ok(())
    }

    /// Opens the provider login selector overlay.
    ///
    /// # Errors
    ///
    /// Returns `TuiError::BusyPrompt` while a prompt is running or core setup
    /// metadata errors.
    pub fn open_login_selector(&mut self, env: &impl EnvProvider) -> Result<(), TuiError> {
        self.runtime.ensure_idle()?;
        let rows = list_provider_setup_rows(&self.config, env)?
            .into_iter()
            .map(AuthProviderRow::from)
            .collect::<Vec<_>>();
        self.app.open_login_selector(rows);
        Ok(())
    }

    /// Opens the provider logout selector overlay.
    ///
    /// # Errors
    ///
    /// Returns `TuiError::BusyPrompt` while a prompt is running or core setup
    /// metadata errors.
    pub fn open_logout_selector(&mut self, env: &impl EnvProvider) -> Result<(), TuiError> {
        self.runtime.ensure_idle()?;
        let rows = list_provider_setup_rows(&self.config, env)?
            .into_iter()
            .map(AuthProviderRow::from)
            .collect::<Vec<_>>();
        self.app.open_logout_selector(rows);
        Ok(())
    }

    /// Opens API-key entry for a selected provider.
    ///
    /// # Errors
    ///
    /// Returns `TuiError::BusyPrompt` while a prompt is running or a typed core
    /// error for unsupported providers.
    pub fn begin_api_key_entry(&mut self, provider_id: impl Into<String>) -> Result<(), TuiError> {
        let provider_id = provider_id.into();
        self.runtime.ensure_idle()?;
        let row = list_provider_setup_rows(
            &self.config,
            &std::collections::BTreeMap::<String, String>::new(),
        )?
        .into_iter()
        .find(|row| row.provider_id == provider_id)
        .ok_or_else(|| AppCoreError::UnsupportedProviderSetup {
            provider: provider_id.clone(),
        })?;
        self.app
            .open_api_key_entry(provider_id, row.provider_display_name);
        Ok(())
    }

    /// Saves a provider API key, reloads persisted config, and rebuilds the idle runtime.
    ///
    /// # Errors
    ///
    /// Returns `TuiError::BusyPrompt` while a prompt is running, provider setup
    /// errors, config reload errors, or runtime preparation errors.
    pub fn submit_api_key(
        &mut self,
        provider_id: impl Into<String>,
        api_key: impl Into<String>,
        env: &impl EnvProvider,
    ) -> Result<(), TuiError> {
        let provider_id = provider_id.into();
        let api_key = api_key.into();
        self.runtime.ensure_idle()?;
        save_provider_api_key(&self.config, &provider_id, &api_key)?;
        self.reload_persisted_config()?;
        let default_model = self
            .config
            .settings
            .default_model
            .clone()
            .unwrap_or_else(|| "gpt-5".to_owned());
        self.rebuild_idle_runtime_for_model(provider_id, default_model, env)?;
        self.app.close_auth_setup();
        Ok(())
    }

    /// Removes stored provider auth and refreshes setup/runtime state.
    ///
    /// # Errors
    ///
    /// Returns `TuiError::BusyPrompt` while a prompt is running, provider setup
    /// errors, config reload errors, or runtime preparation errors.
    pub fn confirm_logout(
        &mut self,
        provider_id: impl Into<String>,
        env: &impl EnvProvider,
    ) -> Result<(), TuiError> {
        let provider_id = provider_id.into();
        self.runtime.ensure_idle()?;
        let should_neutralize_runtime = provider_id == "openai" && self.uses_live_openai_runtime();
        logout_provider(&self.config, &provider_id)?;
        if should_neutralize_runtime {
            self.prompt_block = Some(PromptBlock::MissingOpenAiAuth);
            self.runtime
                .block_idle(TuiError::MissingOpenAiAuthForPrompt.to_string())?;
        }
        self.reload_persisted_config()?;
        if should_neutralize_runtime {
            if self.has_openai_auth(env)? {
                self.rebuild_idle_runtime_for_model(
                    provider_id.clone(),
                    self.app.model_id().to_owned(),
                    env,
                )?;
            } else {
                self.prompt_block = Some(PromptBlock::MissingOpenAiAuth);
                self.runtime
                    .block_idle(TuiError::MissingOpenAiAuthForPrompt.to_string())?;
            }
        }
        self.app.close_auth_setup();
        Ok(())
    }

    /// Rebuilds and swaps the runtime to open a selected session when idle.
    ///
    /// # Errors
    ///
    /// Returns `TuiError::BusyPrompt` while a prompt is running, `TuiError::RuntimeLost`
    /// if the runtime was lost, or core preparation errors if the selected session cannot be
    /// opened.
    pub fn confirm_session_selection(
        &mut self,
        value: impl Into<String>,
        env: &impl EnvProvider,
    ) -> Result<(), TuiError> {
        let value = value.into();
        self.runtime.ensure_idle()?;
        let prompt_options = PromptRunOptions {
            session_selection: SessionSelection::Open(value),
            ..self.prompt_options.clone()
        };
        let prepared = prepare_prompt_run(&self.config, prompt_options.clone(), env)?;
        let model = prepared.runtime.model().clone();
        let transcript = transcript_for_prepared_session(&prepared.runtime)?;
        let prompt_options =
            prompt_options_for_prepared_session(prompt_options, prepared.session_path.as_deref());

        self.runtime.replace_idle(prepared.runtime)?;
        self.prompt_options = prompt_options;
        self.prompt_block = None;
        self.app.set_model(model.provider.0, model.id);
        self.app.replace_transcript(transcript);
        let _ = self.app.close_selector();
        Ok(())
    }

    /// Rebuilds and swaps the runtime to use a selected model when idle.
    ///
    /// # Errors
    ///
    /// Returns `TuiError::BusyPrompt` while a prompt is running, `TuiError::RuntimeLost`
    /// if the runtime was lost, model selector parse errors, or core preparation errors.
    pub fn confirm_model_selection(
        &mut self,
        value: impl Into<String>,
        env: &impl EnvProvider,
    ) -> Result<(), TuiError> {
        let value = value.into();
        self.runtime.ensure_idle()?;
        let (provider, model_id) = parse_model_selector_value(&value)?;
        if provider != "openai" {
            return Err(TuiError::UnsupportedModelProvider { provider });
        }
        if self.prompt_options.mock.is_some() {
            return Err(TuiError::ModelSelectionUnavailableForMock);
        }
        if !self.has_openai_auth(env)? {
            return Err(TuiError::MissingOpenAiAuthForModelSelection);
        }

        let prompt_options = PromptRunOptions {
            provider: Some(CoreProviderArg::OpenAi),
            mock: None,
            model: Some(model_id.clone()),
            ..self.prompt_options.clone()
        };
        let prepared = prepare_prompt_run(&self.config, prompt_options.clone(), env)?;
        let previous_default_provider = self.config.settings.default_provider.clone();
        let previous_default_model = self.config.settings.default_model.clone();
        persist_default_model_for_provider(&self.config, &provider, &model_id)?;
        self.reload_persisted_config()?;
        let mut prepared = prepared;
        if let Err(error) = append_runtime_model_change(&mut prepared.runtime) {
            SettingsFile::update_defaults(
                self.config.paths.settings_path(),
                previous_default_provider.as_deref(),
                previous_default_model.as_deref(),
            )
            .map_err(AppCoreError::from)?;
            self.reload_persisted_config()?;
            return Err(error.into());
        }
        let model = prepared.runtime.model().clone();
        let prompt_options =
            prompt_options_for_prepared_session(prompt_options, prepared.session_path.as_deref());

        self.runtime.replace_idle(prepared.runtime)?;
        self.prompt_options = prompt_options;
        self.prompt_block = None;
        self.app.set_model(model.provider.0, model.id);
        let _ = self.app.close_selector();
        Ok(())
    }

    fn reload_persisted_config(&mut self) -> Result<(), TuiError> {
        self.config.settings = SettingsFile::load(self.config.paths.settings_path())
            .map_err(AppCoreError::from)?
            .headless;
        self.config.openai_auth_file = AuthFile::load(self.config.paths.auth_path())
            .map_err(AppCoreError::from)?
            .into_openai();
        Ok(())
    }

    fn has_openai_auth(&self, env: &impl EnvProvider) -> Result<bool, TuiError> {
        Ok(list_provider_setup_rows(&self.config, env)?
            .into_iter()
            .any(|row| row.provider_id == "openai" && row.selected_auth_source.is_some()))
    }

    fn uses_live_openai_runtime(&self) -> bool {
        self.prompt_options.mock.is_none() && self.app.provider_id() == "openai"
    }

    fn rebuild_idle_runtime_for_model(
        &mut self,
        provider_id: String,
        model_id: String,
        env: &impl EnvProvider,
    ) -> Result<(), TuiError> {
        if provider_id != "openai" {
            return Err(TuiError::UnsupportedModelProvider {
                provider: provider_id,
            });
        }

        let prompt_options = PromptRunOptions {
            provider: Some(CoreProviderArg::OpenAi),
            mock: None,
            model: Some(model_id),
            ..self.prompt_options.clone()
        };
        let prepared = prepare_prompt_run(&self.config, prompt_options.clone(), env)?;
        let model = prepared.runtime.model().clone();
        let prompt_options =
            prompt_options_for_prepared_session(prompt_options, prepared.session_path.as_deref());

        self.runtime.replace_idle(prepared.runtime)?;
        self.prompt_options = prompt_options;
        self.prompt_block = None;
        self.app.set_model(model.provider.0, model.id);
        Ok(())
    }

    fn handle_slash_command(
        &mut self,
        command: SlashCommand,
        tx: UnboundedSender<RuntimeTaskMessage>,
        env: &impl EnvProvider,
    ) -> Result<(), TuiError> {
        match command {
            SlashCommand::Tree => self.open_tree_selector(SessionTreeMode::Switch),
            SlashCommand::Fork => self.open_tree_selector(SessionTreeMode::Fork),
            SlashCommand::New => self.start_new_session(env),
            SlashCommand::Name { name } => self.name_session(name),
            SlashCommand::Resume | SlashCommand::Session => self.open_session_selector(),
            SlashCommand::Compact { instructions } => self.submit_compaction(tx, instructions, env),
            SlashCommand::Help => Err(TuiError::UnsupportedSlashCommand {
                command: "help".to_owned(),
            }),
        }
    }
}

fn tree_selector_rows(rows: Vec<CoreSessionTreeRow>) -> Vec<TreeSelectorRow> {
    rows.into_iter()
        .map(|row| {
            let kind = tree_entry_kind_label(row.kind);
            let label = row
                .label
                .unwrap_or_else(|| format!("{kind} {}", row.entry_id));
            TreeSelectorRow::new(
                row.entry_id,
                label,
                format!("{kind}  {}", row.timestamp),
                row.depth,
                row.on_active_path,
            )
        })
        .collect()
}

const fn tree_entry_kind_label(kind: SessionTreeEntryType) -> &'static str {
    match kind {
        SessionTreeEntryType::Message => "message",
        SessionTreeEntryType::Compaction => "compaction",
        SessionTreeEntryType::BranchSummary => "branch summary",
        SessionTreeEntryType::Label => "label",
        SessionTreeEntryType::ModelChange => "model change",
        SessionTreeEntryType::ThinkingLevelChange => "thinking change",
        SessionTreeEntryType::SessionInfo => "session info",
        SessionTreeEntryType::Custom => "custom",
        SessionTreeEntryType::CustomMessage => "custom message",
    }
}

fn parse_model_selector_value(value: &str) -> Result<(String, String), TuiError> {
    let Some((provider, model_id)) = value.split_once('/') else {
        return Err(TuiError::InvalidModelSelection {
            value: value.to_owned(),
        });
    };
    if provider.is_empty() || model_id.is_empty() || model_id.contains('/') {
        return Err(TuiError::InvalidModelSelection {
            value: value.to_owned(),
        });
    }

    Ok((provider.to_owned(), model_id.to_owned()))
}

fn transcript_for_prepared_session<P>(
    runtime: &pi_agent_runtime::AgentRuntime<P>,
) -> Result<Transcript, TuiError>
where
    P: pi_ai_provider::ProviderClient,
{
    let messages = runtime
        .session()
        .active_messages()
        .map_err(AppCoreError::from)?;
    Ok(Transcript::from_messages(&messages))
}

fn prompt_options_for_prepared_session(
    mut prompt_options: PromptRunOptions,
    session_path: Option<&Path>,
) -> PromptRunOptions {
    if let Some(session_path) = session_path {
        prompt_options.session_selection =
            SessionSelection::Open(session_path.to_string_lossy().into_owned());
    }
    prompt_options
}

fn compaction_settings(config: &CoreConfig) -> CompactionSettings {
    CompactionSettings::normalized(
        config.settings.compaction.enabled,
        config.settings.compaction.reserve_tokens,
        config.settings.compaction.keep_recent_tokens,
    )
}

fn current_session_path(prompt_options: &PromptRunOptions) -> Result<PathBuf, TuiError> {
    match &prompt_options.session_selection {
        SessionSelection::Open(path) => Ok(PathBuf::from(path)),
        SessionSelection::New
        | SessionSelection::NoSession
        | SessionSelection::ContinueLatest
        | SessionSelection::Fork(_) => Err(AppCoreError::InvalidSessionSelector {
            selector: "<current session>".to_owned(),
        }
        .into()),
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum TuiEvent {
    Action(TuiAction),
    Runtime(RuntimeEvent),
    RuntimeError(String),
}

#[derive(Debug)]
pub struct EventLoop<D>
where
    D: TuiRuntimeDriver,
{
    app: TuiApp,
    driver: D,
    should_exit: bool,
}

impl<D> EventLoop<D>
where
    D: TuiRuntimeDriver,
{
    #[must_use]
    pub const fn new(app: TuiApp, driver: D) -> Self {
        Self {
            app,
            driver,
            should_exit: false,
        }
    }

    pub fn handle_event(&mut self, event: TuiEvent) {
        match event {
            TuiEvent::Action(action) => self.handle_action(action),
            TuiEvent::Runtime(event) => self.app.apply_runtime_event(event),
            TuiEvent::RuntimeError(message) => self.app.fail_prompt(message),
        }
    }

    #[must_use]
    pub const fn app(&self) -> &TuiApp {
        &self.app
    }

    pub fn app_mut(&mut self) -> &mut TuiApp {
        &mut self.app
    }

    #[must_use]
    pub const fn driver(&self) -> &D {
        &self.driver
    }

    pub fn driver_mut(&mut self) -> &mut D {
        &mut self.driver
    }

    #[must_use]
    pub const fn should_exit(&self) -> bool {
        self.should_exit
    }

    fn handle_action(&mut self, action: TuiAction) {
        let command = self.app.apply_action(action);
        match command {
            Some(AppCommand::SubmitPrompt { prompt }) => self.driver.submit_prompt(prompt),
            Some(AppCommand::AbortPrompt) => self.driver.abort(),
            Some(AppCommand::Quit) => {
                self.should_exit = true;
            }
            Some(
                AppCommand::OpenSessionSelector
                | AppCommand::OpenModelSelector
                | AppCommand::OpenTree
                | AppCommand::OpenForkTree
                | AppCommand::SwitchTreeEntry { .. }
                | AppCommand::ForkFromTreeEntry { .. }
                | AppCommand::StartNewSession
                | AppCommand::NameSession { .. }
                | AppCommand::OpenResumeSelector
                | AppCommand::ConfirmSelector { .. }
                | AppCommand::CancelSelector { .. }
                | AppCommand::CancelTreeSelector { .. }
                | AppCommand::OpenLogin
                | AppCommand::OpenLogout
                | AppCommand::ConfirmLoginProvider { .. }
                | AppCommand::SubmitApiKey { .. }
                | AppCommand::ConfirmLogoutProvider { .. }
                | AppCommand::CancelAuthSetup,
            )
            | None => {}
        }
    }
}
