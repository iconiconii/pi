#![forbid(unsafe_code)]
#![allow(clippy::module_name_repetitions)]

pub mod handler;
pub mod types;

pub use handler::{RpcActiveAbort, RpcHandler, RpcRuntime};
pub use types::{
    RpcCommand, RpcCompactedResult, RpcError, RpcOutput, RpcPromptResult, RpcResponse,
    RpcResponseResult, RpcSessionState, RpcTreeRow, RpcTreeRowKind,
};
