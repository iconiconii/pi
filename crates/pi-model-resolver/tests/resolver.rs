use std::collections::BTreeMap;

use pi_ai_provider::ProviderError;
use pi_ai_types::model::{ModelCapabilities, ModelId, ProviderId, ThinkingLevel};
use pi_model_resolver::{ModelResolver, ModelResolverError, RequiredCapability};
use pi_provider_registry::ProviderRegistry;

#[test]
fn resolves_explicit_openai_model() {
    let model_resolver = resolver();

    let resolved_model = model_resolver
        .resolve("openai/gpt-5")
        .expect("explicit OpenAI model should resolve");

    assert_eq!(resolved_model.model, model_id("openai", "gpt-5"));
}

#[test]
fn uses_static_openai_model_metadata() {
    let model_resolver = resolver();

    let resolved_model = model_resolver
        .resolve("openai/gpt-5")
        .expect("OpenAI metadata should be static");

    assert_eq!(
        resolved_model.capabilities,
        ModelCapabilities {
            tools: true,
            vision: true,
            thinking: Some(ThinkingLevel::High),
            json_output: true,
        }
    );
}

#[test]
fn rejects_unknown_provider() {
    let model_resolver = resolver();

    let error = model_resolver
        .resolve("anthropic/claude-opus-4")
        .expect_err("unknown providers should fail");

    assert_eq!(
        error,
        ModelResolverError::UnknownProvider {
            provider: ProviderId("anthropic".into()),
        }
    );
}

#[test]
fn rejects_unknown_model_for_known_provider() {
    let model_resolver = resolver();

    let error = model_resolver
        .resolve("openai/unknown-model")
        .expect_err("unknown models should fail");

    assert_eq!(
        error,
        ModelResolverError::UnknownModel {
            model: model_id("openai", "unknown-model"),
        }
    );
}

#[test]
fn does_not_provide_hidden_live_default_model() {
    let model_resolver = resolver();

    let error = model_resolver
        .resolve("")
        .expect_err("callers must pass an explicit provider/model id");

    assert_eq!(
        error,
        ModelResolverError::InvalidModelId {
            input: String::new()
        }
    );
}

#[test]
fn rejects_missing_openai_auth_when_constructing_client() {
    let registry = ProviderRegistry::builtin();
    let env = BTreeMap::<String, String>::new();

    let Err(error) = registry.openai_client_from_env(&env) else {
        panic!("missing auth should fail before client construction succeeds");
    };

    assert!(matches!(error, ProviderError::MissingAuth { .. }));
    assert!(error.message().contains("OPENAI_API_KEY"));
}

#[test]
fn validates_tool_capability_for_requested_model() {
    let model_resolver = resolver();

    let error = model_resolver
        .resolve_for_request(
            model_id("openai", "text-embedding-3-small"),
            [RequiredCapability::Tools],
        )
        .expect_err("models without tool support should reject tool requests");

    assert_eq!(
        error,
        ModelResolverError::UnsupportedCapability {
            model: model_id("openai", "text-embedding-3-small"),
            capability: RequiredCapability::Tools,
        }
    );
}

#[test]
fn validates_multiple_typed_capabilities_for_requested_model() {
    let model_resolver = resolver();
    let resolved_model = model_resolver
        .resolve_for_request(
            model_id("openai", "gpt-5"),
            [
                RequiredCapability::Tools,
                RequiredCapability::Vision,
                RequiredCapability::Thinking,
                RequiredCapability::JsonOutput,
            ],
        )
        .expect("gpt-5 should satisfy all first-pass capabilities");

    assert_eq!(resolved_model.model, model_id("openai", "gpt-5"));
}

#[test]
fn builtin_models_are_listed_in_stable_order() {
    let model_resolver = resolver();

    let models = model_resolver.list_models();
    let ids = models
        .iter()
        .map(|entry| entry.model.id.as_str())
        .collect::<Vec<_>>();

    assert_eq!(
        ids,
        vec![
            "gpt-5",
            "gpt-5-mini",
            "gpt-5-nano",
            "text-embedding-3-small",
        ]
    );
}

#[test]
fn listed_model_capabilities_match_resolve() {
    let model_resolver = resolver();

    for entry in model_resolver.list_models() {
        let resolved = model_resolver
            .resolve_model(entry.model.clone())
            .expect("listed model should resolve");

        assert_eq!(entry.capabilities, resolved.capabilities);
    }
}

fn resolver() -> ModelResolver {
    ModelResolver::new(ProviderRegistry::builtin())
}

fn model_id(provider: &str, id: &str) -> ModelId {
    ModelId {
        provider: ProviderId(provider.into()),
        id: id.into(),
    }
}
