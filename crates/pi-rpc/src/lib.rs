#![forbid(unsafe_code)]
#![allow(clippy::module_name_repetitions)]

pub mod handler;
pub mod types;

pub use handler::{RpcHandler, RpcRuntime};
pub use types::{RpcCommand, RpcError, RpcResponse, RpcResponseResult, RpcSessionState};
