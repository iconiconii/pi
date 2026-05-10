#![forbid(unsafe_code)]
#![allow(clippy::module_name_repetitions)]

pub mod error;
pub mod request;
pub mod stream;

pub use error::ProviderError;
pub use request::ProviderRequest;
pub use stream::{ProviderClient, ProviderEventStream};
