#![forbid(unsafe_code)]

use std::path::Path;

use pi_ai_types::runtime::RuntimeEvent;
use pi_app_core::{
    AppCoreError, CoreConfig, CoreProviderArg, PromptRunOptions, SessionSelection,
    append_runtime_model_change, list_core_sessions, list_supported_model_rows, prepare_prompt_run,
};
use pi_auth_config::EnvProvider;
use tokio::sync::mpsc::UnboundedSender;

use crate::{
    TuiError,
    app::{AppCommand, SelectorItem, TuiApp},
    keymap::TuiAction,
    runtime_task::{RuntimeController, RuntimeTaskMessage},
    transcript::Transcript,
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
        self.runtime.submit_prompt(prompt.clone(), tx)?;
        self.app.begin_prompt(prompt);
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

    /// Opens the supported model selector overlay.
    ///
    /// # Errors
    ///
    /// Currently infallible, but returns `Result` to match selector command handling.
    pub fn open_model_selector(&mut self) -> Result<(), TuiError> {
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

        let prompt_options = PromptRunOptions {
            provider: Some(CoreProviderArg::OpenAi),
            mock: None,
            model: Some(model_id),
            ..self.prompt_options.clone()
        };
        let mut prepared = prepare_prompt_run(&self.config, prompt_options.clone(), env)?;
        append_runtime_model_change(&mut prepared.runtime)?;
        let model = prepared.runtime.model().clone();
        let prompt_options =
            prompt_options_for_prepared_session(prompt_options, prepared.session_path.as_deref());

        self.runtime.replace_idle(prepared.runtime)?;
        self.prompt_options = prompt_options;
        self.app.set_model(model.provider.0, model.id);
        let _ = self.app.close_selector();
        Ok(())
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
                | AppCommand::ConfirmSelector { .. }
                | AppCommand::CancelSelector { .. }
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
