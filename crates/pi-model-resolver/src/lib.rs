#![forbid(unsafe_code)]
#![allow(clippy::module_name_repetitions)]

pub mod error;
pub mod resolver;

pub use error::ModelResolverError;
pub use resolver::{
    ModelCatalogEntry, ModelCatalogSource, ModelResolver, RequiredCapability, ResolvedModel,
};
