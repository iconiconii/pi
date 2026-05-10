use async_trait::async_trait;
use pi_ai_types::runtime::RuntimeEvent;

use crate::types::{RpcCommand, RpcError, RpcResponse, RpcResponseResult, RpcSessionState};

#[async_trait]
pub trait RpcRuntime {
    async fn prompt(&mut self, message: String) -> Result<Vec<RuntimeEvent>, RpcError>;
    async fn state(&self) -> Result<RpcSessionState, RpcError>;
    async fn abort(&mut self) -> Result<(), RpcError>;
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

    pub async fn handle(&mut self, command: RpcCommand) -> RpcResponse {
        let id = command.id().cloned();
        match command {
            RpcCommand::Prompt { message, .. } => match self.runtime.prompt(message).await {
                Ok(events) => RpcResponse::success(id, RpcResponseResult::Prompt { events }),
                Err(error) => RpcResponse::error(id, error),
            },
            RpcCommand::GetState { .. } => match self.runtime.state().await {
                Ok(state) => RpcResponse::success(id, RpcResponseResult::State { state }),
                Err(error) => RpcResponse::error(id, error),
            },
            RpcCommand::Abort { .. } => match self.runtime.abort().await {
                Ok(()) => RpcResponse::success(id, RpcResponseResult::Abort {}),
                Err(error) => RpcResponse::error(id, error),
            },
        }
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
