#![forbid(unsafe_code)]
#![allow(clippy::module_name_repetitions)]

pub mod client;
pub mod error;
pub(crate) mod request;
pub mod sse;
pub(crate) mod wire;

pub use client::OpenAiProvider;
pub use error::OpenAiError;
