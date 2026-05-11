#![forbid(unsafe_code)]

use pi_ai_types::runtime::RuntimeEvent;
use pi_app_core::{CoreConfig, PreparedPromptRun, PromptRunOptions, prepare_prompt_run};
use pi_auth_config::EnvProvider;

use crate::{
    TuiError,
    app::{AppCommand, TuiApp},
    keymap::TuiAction,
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
    prepared: PreparedPromptRun,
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

        Ok(Self { app, prepared })
    }

    #[must_use]
    pub const fn app(&self) -> &TuiApp {
        &self.app
    }

    pub fn app_mut(&mut self) -> &mut TuiApp {
        &mut self.app
    }

    /// Submits a prompt to the runtime and applies streamed events to the TUI state.
    ///
    /// # Errors
    ///
    /// Returns runtime errors from provider, session, tool, or abort handling.
    pub async fn submit_prompt(&mut self, prompt: String) -> Result<(), TuiError> {
        self.app.begin_prompt(prompt.clone());
        let app = &mut self.app;
        let result = self
            .prepared
            .runtime
            .prompt_with_event_sink(prompt, |event| {
                app.apply_runtime_event(event.clone());
                Ok(())
            })
            .await;

        match result {
            Ok(_) => Ok(()),
            Err(error) => {
                app.fail_prompt(error.to_string());
                Err(error.into())
            }
        }
    }

    pub fn abort(&self) {
        self.prepared.runtime.abort();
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
