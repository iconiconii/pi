#![forbid(unsafe_code)]
#![allow(clippy::module_name_repetitions)]

pub mod error;
pub mod resolver;

pub use error::ModelResolverError;
pub use resolver::{ModelResolver, RequiredCapability, ResolvedModel};
