#![forbid(unsafe_code)]

use pi_agent_runtime::{AgentRuntime, RuntimeAbortHandle, RuntimeError};
use pi_ai_provider::ProviderClient;
use pi_ai_types::runtime::RuntimeEvent;
use tokio::{
    sync::mpsc::UnboundedSender,
    task::{AbortHandle, JoinHandle},
};

use crate::TuiError;

pub enum RuntimeTaskMessage {
    Event(RuntimeEvent),
    Finished {
        runtime: Box<AgentRuntime<Box<dyn ProviderClient>>>,
        result: Result<(), RuntimeError>,
    },
    /// Sent by the join monitor when the prompt task exits without sending `Finished`
    /// (e.g. due to a panic). The runtime is permanently lost in this case.
    Crashed {
        message: String,
    },
}

enum ControllerState {
    Idle(Box<AgentRuntime<Box<dyn ProviderClient>>>),
    Running {
        /// Signals the provider/tool loop to stop (produces `RuntimeError::Aborted` in `Finished`).
        runtime_abort: RuntimeAbortHandle,
        /// Cancels the tokio prompt task directly on Drop. Separate from `runtime_abort` so that
        /// user-facing abort still goes through the runtime path and produces a typed result,
        /// while Drop uses this for unconditional task cancellation.
        prompt_abort: AbortHandle,
        /// Awaits the prompt task; cancelled on Drop to prevent the monitor from outliving us.
        monitor: JoinHandle<()>,
    },
    /// Runtime was lost after a task crash; no new prompts can be submitted.
    Lost {
        message: String,
    },
    /// Idle runtime was intentionally discarded; setup actions can recover it.
    Blocked {
        message: String,
    },
}

pub struct RuntimeController {
    state: ControllerState,
}

impl RuntimeController {
    #[must_use]
    pub fn new(runtime: AgentRuntime<Box<dyn ProviderClient>>) -> Self {
        Self {
            state: ControllerState::Idle(Box::new(runtime)),
        }
    }

    #[must_use]
    pub fn is_running(&self) -> bool {
        matches!(self.state, ControllerState::Running { .. })
    }

    /// Spawns a task to run the prompt, streaming events through `tx`.
    ///
    /// A join-monitor task is also spawned. If the prompt task panics, the monitor
    /// sends `RuntimeTaskMessage::Crashed` so the UI can recover to an error state.
    ///
    /// # Errors
    ///
    /// - `TuiError::BusyPrompt` if a prompt is already in flight.
    /// - `TuiError::RuntimeLost` if the runtime was lost after a previous task crash.
    pub fn submit_prompt(
        &mut self,
        prompt: String,
        tx: UnboundedSender<RuntimeTaskMessage>,
    ) -> Result<(), TuiError> {
        match &self.state {
            ControllerState::Running { .. } => return Err(TuiError::BusyPrompt),
            ControllerState::Lost { message } | ControllerState::Blocked { message } => {
                return Err(TuiError::RuntimeLost {
                    message: message.clone(),
                });
            }
            ControllerState::Idle(_) => {}
        }

        // Take the runtime out of Idle.
        let ControllerState::Idle(mut runtime) = std::mem::replace(
            &mut self.state,
            ControllerState::Lost {
                message: "transitioning".to_owned(),
            },
        ) else {
            unreachable!("just matched Idle above");
        };

        let runtime_abort = runtime.abort_handle();
        let monitor_tx = tx.clone();

        let prompt_handle = tokio::spawn(async move {
            let result = runtime
                .prompt_with_event_sink(prompt, |event| {
                    tx.send(RuntimeTaskMessage::Event(event.clone()))
                        .map_err(|err| RuntimeError::EventSink {
                            message: err.to_string(),
                        })
                })
                .await
                .map(|_| ());

            let _ = tx.send(RuntimeTaskMessage::Finished { runtime, result });
        });

        let prompt_abort = prompt_handle.abort_handle();
        let monitor = spawn_join_monitor(prompt_handle, monitor_tx);
        self.state = ControllerState::Running {
            runtime_abort,
            prompt_abort,
            monitor,
        };
        Ok(())
    }

    pub fn abort(&self) {
        if let ControllerState::Running { runtime_abort, .. } = &self.state {
            runtime_abort.abort();
        }
    }

    /// Verifies that the runtime can be replaced without changing controller state.
    ///
    /// # Errors
    ///
    /// - `TuiError::BusyPrompt` if a prompt is already in flight.
    /// - `TuiError::RuntimeLost` if the runtime was lost after a previous task crash.
    pub fn ensure_idle(&self) -> Result<(), TuiError> {
        match &self.state {
            ControllerState::Idle(_) | ControllerState::Blocked { .. } => Ok(()),
            ControllerState::Running { .. } => Err(TuiError::BusyPrompt),
            ControllerState::Lost { message } => Err(TuiError::RuntimeLost {
                message: message.clone(),
            }),
        }
    }

    /// Replaces the owned runtime only when no prompt is running.
    ///
    /// # Errors
    ///
    /// - `TuiError::BusyPrompt` if a prompt is already in flight.
    /// - `TuiError::RuntimeLost` if the runtime was lost after a previous task crash.
    pub fn replace_idle(
        &mut self,
        runtime: AgentRuntime<Box<dyn ProviderClient>>,
    ) -> Result<(), TuiError> {
        match &self.state {
            ControllerState::Idle(_) | ControllerState::Blocked { .. } => {
                self.state = ControllerState::Idle(Box::new(runtime));
                Ok(())
            }
            ControllerState::Running { .. } => Err(TuiError::BusyPrompt),
            ControllerState::Lost { message } => Err(TuiError::RuntimeLost {
                message: message.clone(),
            }),
        }
    }

    pub fn finish(&mut self, runtime: Box<AgentRuntime<Box<dyn ProviderClient>>>) {
        debug_assert!(
            self.is_running(),
            "finish() called while controller is not Running"
        );
        self.state = ControllerState::Idle(runtime);
    }

    pub fn mark_crashed(&mut self, message: String) {
        self.state = ControllerState::Lost { message };
    }

    /// Discards the idle runtime and leaves the controller recoverable by `replace_idle`.
    ///
    /// # Errors
    ///
    /// Returns `TuiError::BusyPrompt` if a prompt is running, or `TuiError::RuntimeLost`
    /// if a previous task crash already made the runtime unrecoverable.
    pub fn block_idle(&mut self, message: String) -> Result<(), TuiError> {
        match &self.state {
            ControllerState::Idle(_) | ControllerState::Blocked { .. } => {
                self.state = ControllerState::Blocked { message };
                Ok(())
            }
            ControllerState::Running { .. } => Err(TuiError::BusyPrompt),
            ControllerState::Lost { message } => Err(TuiError::RuntimeLost {
                message: message.clone(),
            }),
        }
    }
}

impl Drop for RuntimeController {
    fn drop(&mut self) {
        // Three-step best-effort cleanup when a prompt is in flight:
        // 1. Signal the runtime to stop (provider/tool loop).
        // 2. Cancel the prompt tokio task directly so it cannot run further even if
        //    the runtime abort signal is not checked promptly.
        // 3. Cancel the monitor task so it does not outlive the controller.
        if let ControllerState::Running {
            runtime_abort,
            prompt_abort,
            monitor,
        } = &self.state
        {
            runtime_abort.abort();
            prompt_abort.abort();
            monitor.abort();
        }
    }
}

/// Spawns a monitor task that awaits `prompt_handle`. If the task exits with a panic
/// (`JoinError::is_panic()`), the monitor sends `Crashed` through `tx`.
///
/// Returns a `JoinHandle` for the monitor itself so the caller can abort it on drop.
#[must_use]
pub fn spawn_join_monitor(
    prompt_handle: JoinHandle<()>,
    tx: UnboundedSender<RuntimeTaskMessage>,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        match prompt_handle.await {
            Ok(()) => {}
            Err(join_err) => {
                let message = if join_err.is_panic() {
                    "runtime task panicked".to_owned()
                } else {
                    "runtime task was cancelled".to_owned()
                };
                let _ = tx.send(RuntimeTaskMessage::Crashed { message });
            }
        }
    })
}
