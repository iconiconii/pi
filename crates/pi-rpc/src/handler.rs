use async_trait::async_trait;
use pi_ai_types::runtime::RuntimeEvent;
use std::sync::Arc;

use crate::types::{
    RpcCommand, RpcCompactedResult, RpcError, RpcOutput, RpcPromptResult, RpcResponse,
    RpcResponseResult, RpcSessionState, RpcTreeRow,
};

#[async_trait(?Send)]
pub trait RpcRuntime {
    async fn prompt<F>(&mut self, message: String, sink: F) -> Result<RpcPromptResult, RpcError>
    where
        F: FnMut(RuntimeEvent) -> Result<(), RpcError> + Send;

    async fn state(&self) -> Result<RpcSessionState, RpcError>;
    async fn abort(&mut self) -> Result<(), RpcError>;
    async fn tree(&self) -> Result<Vec<RpcTreeRow>, RpcError>;
    async fn switch_leaf(&mut self, entry_id: String) -> Result<(), RpcError>;
    async fn compact(
        &mut self,
        instructions: Option<String>,
    ) -> Result<RpcCompactedResult, RpcError>;

    fn active_abort(&self) -> Option<RpcActiveAbort> {
        None
    }
}

#[derive(Clone)]
pub struct RpcActiveAbort {
    abort: Arc<dyn Fn() + Send + Sync>,
}

impl RpcActiveAbort {
    #[must_use]
    pub fn new(abort: impl Fn() + Send + Sync + 'static) -> Self {
        Self {
            abort: Arc::new(abort),
        }
    }

    pub fn abort(&self) {
        (self.abort)();
    }
}

impl std::fmt::Debug for RpcActiveAbort {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("RpcActiveAbort")
            .finish_non_exhaustive()
    }
}

#[derive(Debug)]
pub struct RpcHandler<R> {
    runtime: R,
}

impl<R> RpcHandler<R>
where
    R: RpcRuntime,
{
    #[must_use]
    pub const fn new(runtime: R) -> Self {
        Self { runtime }
    }

    /// Handles one RPC command and emits protocol outputs through `output`.
    ///
    /// # Errors
    ///
    /// Returns an error if the output sink rejects an emitted output.
    pub async fn handle<F>(&mut self, command: RpcCommand, mut output: F) -> Result<(), RpcError>
    where
        F: FnMut(RpcOutput) -> Result<(), RpcError> + Send,
    {
        let id = command.id().cloned();
        let response = match command {
            RpcCommand::Prompt { message, .. } => {
                let event_id = id.clone();
                let mut event_sink_error = None;
                let response = match self
                    .runtime
                    .prompt(message, |event| {
                        let result = output(RpcOutput::Event {
                            id: event_id.clone(),
                            event,
                        });
                        if let Err(error) = &result {
                            event_sink_error = Some(error.clone());
                        }
                        result
                    })
                    .await
                {
                    Ok(result) => RpcResponse::success(
                        id,
                        RpcResponseResult::Prompt {
                            session_id: result.session_id,
                        },
                    ),
                    Err(error) => RpcResponse::error(id, error),
                };

                if let Some(error) = event_sink_error {
                    return Err(error);
                }

                response
            }
            RpcCommand::GetState { .. } => match self.runtime.state().await {
                Ok(state) => RpcResponse::success(
                    id,
                    RpcResponseResult::State {
                        state: Box::new(state),
                    },
                ),
                Err(error) => RpcResponse::error(id, error),
            },
            RpcCommand::Abort { .. } => match self.runtime.abort().await {
                Ok(()) => RpcResponse::success(id, RpcResponseResult::Abort {}),
                Err(error) => RpcResponse::error(id, error),
            },
            RpcCommand::GetTree { .. } => match self.runtime.tree().await {
                Ok(rows) => RpcResponse::success(id, RpcResponseResult::Tree { rows }),
                Err(error) => RpcResponse::error(id, error),
            },
            RpcCommand::SwitchLeaf { entry_id, .. } => {
                match self.runtime.switch_leaf(entry_id).await {
                    Ok(()) => RpcResponse::success(id, RpcResponseResult::SwitchLeaf {}),
                    Err(error) => RpcResponse::error(id, error),
                }
            }
            RpcCommand::Compact { instructions, .. } => {
                match self.runtime.compact(instructions).await {
                    Ok(result) => RpcResponse::success(
                        id,
                        RpcResponseResult::Compacted {
                            entry_id: result.entry_id,
                            first_kept_entry_id: result.first_kept_entry_id,
                            tokens_before: result.tokens_before,
                        },
                    ),
                    Err(error) => RpcResponse::error(id, error),
                }
            }
            RpcCommand::Shutdown { .. } => RpcResponse::success(id, RpcResponseResult::Shutdown {}),
        };

        output(RpcOutput::Response(response))
    }

    #[must_use]
    pub const fn runtime(&self) -> &R {
        &self.runtime
    }

    #[must_use]
    pub const fn runtime_mut(&mut self) -> &mut R {
        &mut self.runtime
    }
}
