#![forbid(unsafe_code)]

use pi_ai_types::runtime::RuntimeEvent;
use pi_app_core::{CoreConfig, PromptRunOptions, prepare_prompt_run};
use pi_auth_config::EnvProvider;
use tokio::sync::mpsc::UnboundedSender;

use crate::{
    TuiError,
    app::{AppCommand, TuiApp},
    keymap::TuiAction,
    runtime_task::{RuntimeController, RuntimeTaskMessage},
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
}

impl TuiSession {
    /// Starts a TUI session over the shared app-core runtime preparation path.
    ///
    /// # Errors
    ///
    /// Returns config, provider, session, or runtime preparation errors.
    pub fn start(options: TuiCoreOptions, env: &impl EnvProvider) -> Result<Self, TuiError> {
        let prepared = prepare_prompt_run(&options.config, options.prompt_options, env)?;
        let model = prepared.runtime.model().clone();
        let app = TuiApp::new(model.provider.0, model.id);

        Ok(Self {
            app,
            runtime: RuntimeController::new(prepared.runtime),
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
            None => {}
        }
    }
}
