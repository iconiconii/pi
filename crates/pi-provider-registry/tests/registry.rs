use std::collections::BTreeMap;

use pi_ai_provider::ProviderError;
use pi_ai_types::model::ProviderId;
use pi_provider_registry::{ProviderCapability, ProviderRegistry, ProviderRegistryError};

#[test]
fn builtin_registry_registers_openai_provider() {
    let registry = ProviderRegistry::builtin();

    let descriptor = registry
        .get(&ProviderId("openai".into()))
        .expect("OpenAI should be registered");

    assert_eq!(descriptor.id, ProviderId("openai".into()));
}

#[test]
fn unknown_provider_returns_typed_error() {
    let registry = ProviderRegistry::builtin();

    let error = registry
        .get(&ProviderId("anthropic".into()))
        .expect_err("unknown providers should fail");

    assert_eq!(
        error,
        ProviderRegistryError::UnknownProvider {
            provider: ProviderId("anthropic".into()),
        }
    );
}

#[test]
fn registry_exposes_openai_provider_capabilities() {
    let registry = ProviderRegistry::builtin();

    let descriptor = registry
        .get(&ProviderId("openai".into()))
        .expect("OpenAI should be registered");

    assert!(
        descriptor
            .capabilities
            .supports(ProviderCapability::Streaming)
    );
    assert!(descriptor.capabilities.supports(ProviderCapability::Tools));
    assert!(descriptor.capabilities.supports(ProviderCapability::Vision));
    assert!(
        descriptor
            .capabilities
            .supports(ProviderCapability::Thinking)
    );
    assert!(
        descriptor
            .capabilities
            .supports(ProviderCapability::JsonOutput)
    );
}

#[test]
fn openai_client_construction_rejects_missing_auth_without_network() {
    let registry = ProviderRegistry::builtin();
    let env = BTreeMap::<String, String>::new();

    let Err(error) = registry.openai_client_from_env(&env) else {
        panic!("missing auth should fail before client construction succeeds");
    };

    assert!(matches!(error, ProviderError::MissingAuth { .. }));
    assert!(error.message().contains("OPENAI_API_KEY"));
}
