#![forbid(unsafe_code)]
#![allow(clippy::module_name_repetitions)]

pub mod registry;

pub use registry::{
    ProviderCapabilities, ProviderCapability, ProviderDescriptor, ProviderRegistry,
    ProviderRegistryError,
};
