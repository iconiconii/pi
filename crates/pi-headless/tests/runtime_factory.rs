use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

use pi_ai_types::model::{ModelId, ProviderId, ThinkingLevel};
use pi_app_config::HeadlessSettings;
use pi_auth_config::{EnvProvider, OpenAiAuthFileEntry, SecretString};
use pi_headless::{
    HeadlessError, MockArg, ProviderArg, ProviderSelection, RuntimeFactory, RuntimeFactoryOptions,
    select_provider, select_provider_from_env,
};
use pi_model_resolver::ModelResolverError;
use pi_session::{SessionHeader, SessionStore};

#[test]
fn mock_provider_construction_does_not_read_openai_base_url() {
    let env = PanickingEnv::on(["OPENAI_BASE_URL"]);
    let factory = RuntimeFactory::new(&env, None);
    let session = session_store("mock-no-base-url");

    let runtime = factory
        .create(RuntimeFactoryOptions {
            provider: ProviderSelection::MockOpenAiText,
            session,
            tools: Vec::new(),
            thinking_level: ThinkingLevel::Low,
            system_prompt: None,
        })
        .expect("mock provider construction should not read live auth env");

    assert_eq!(runtime.model(), &model_id("openai-text", "openai-text"));
    assert!(!env.was_read("OPENAI_BASE_URL"));
}

#[test]
fn live_openai_construction_requires_explicit_model() {
    let settings = HeadlessSettings {
        default_provider: Some("openai".into()),
        ..HeadlessSettings::default()
    };

    let error = select_provider(None, None, None, &settings)
        .expect_err("live provider selection without CLI or settings model should fail");

    assert!(matches!(error, HeadlessError::MissingModel));
}

#[test]
fn settings_model_is_used_when_cli_model_is_absent() {
    let settings = HeadlessSettings {
        default_model: Some("gpt-5-mini".into()),
        ..HeadlessSettings::default()
    };

    let selection = select_provider(Some(ProviderArg::OpenAi), None, None, &settings)
        .expect("settings defaultModel is explicit user config");

    assert_eq!(
        selection,
        ProviderSelection::LiveOpenAi {
            model: "gpt-5-mini".into(),
        }
    );
}

#[test]
fn env_model_is_used_when_cli_and_settings_models_are_absent() {
    let env = BTreeMap::from([("PI_OPENAI_SMOKE_MODEL", "gpt-5-nano")]);
    let settings = HeadlessSettings::default();

    let selection =
        select_provider_from_env(Some(ProviderArg::OpenAi), None, None, &settings, &env)
            .expect("env model is explicit user config");

    assert_eq!(
        selection,
        ProviderSelection::LiveOpenAi {
            model: "gpt-5-nano".into(),
        }
    );
}

#[test]
fn cli_model_prevents_lower_priority_model_env_read() {
    let env = PanickingEnv::on(["PI_OPENAI_SMOKE_MODEL"]);
    let settings = HeadlessSettings::default();

    let selection = select_provider_from_env(
        Some(ProviderArg::OpenAi),
        None,
        Some("gpt-5"),
        &settings,
        &env,
    )
    .expect("CLI model should be used without env fallback");

    assert_eq!(
        selection,
        ProviderSelection::LiveOpenAi {
            model: "gpt-5".into(),
        }
    );
    assert!(!env.was_read("PI_OPENAI_SMOKE_MODEL"));
}

#[test]
fn settings_model_prevents_lower_priority_model_env_read() {
    let env = PanickingEnv::on(["PI_OPENAI_SMOKE_MODEL"]);
    let settings = HeadlessSettings {
        default_model: Some("gpt-5-mini".into()),
        ..HeadlessSettings::default()
    };

    let selection =
        select_provider_from_env(Some(ProviderArg::OpenAi), None, None, &settings, &env)
            .expect("settings model should be used without env fallback");

    assert_eq!(
        selection,
        ProviderSelection::LiveOpenAi {
            model: "gpt-5-mini".into(),
        }
    );
    assert!(!env.was_read("PI_OPENAI_SMOKE_MODEL"));
}

#[test]
fn mock_provider_selection_does_not_read_model_env() {
    let env = PanickingEnv::on(["PI_OPENAI_SMOKE_MODEL"]);
    let settings = HeadlessSettings::default();

    let selection =
        select_provider_from_env(None, Some(MockArg::OpenAiText), None, &settings, &env)
            .expect("mock selection should not read live model env");

    assert_eq!(selection, ProviderSelection::MockOpenAiText);
    assert!(!env.was_read("PI_OPENAI_SMOKE_MODEL"));
}

#[test]
fn env_auth_wins_over_auth_file() {
    let env = BTreeMap::from([
        ("OPENAI_API_KEY", "sk-env-key"),
        ("OPENAI_BASE_URL", "not a url"),
    ]);
    let file = OpenAiAuthFileEntry {
        api_key: SecretString::new("sk-file-key"),
        base_url: None,
    };
    let factory = RuntimeFactory::new(&env, Some(file));
    let session = session_store("env-auth-wins");

    let result = factory.create(RuntimeFactoryOptions {
        provider: ProviderSelection::LiveOpenAi {
            model: "gpt-5".into(),
        },
        session,
        tools: Vec::new(),
        thinking_level: ThinkingLevel::High,
        system_prompt: None,
    });

    let Err(error) = result else {
        panic!("invalid env auth should win over auth file fallback");
    };
    let HeadlessError::Provider(provider_error) = error else {
        panic!("expected provider auth error, got {error:?}");
    };
    assert!(provider_error.message().contains("OPENAI_BASE_URL"));
}

#[test]
fn auth_file_is_used_when_env_is_absent() {
    let env = BTreeMap::<String, String>::new();
    let file = OpenAiAuthFileEntry {
        api_key: SecretString::new("sk-file-key"),
        base_url: None,
    };
    let factory = RuntimeFactory::new(&env, Some(file));
    let session = session_store("auth-file-used");

    let runtime = factory
        .create(RuntimeFactoryOptions {
            provider: ProviderSelection::LiveOpenAi {
                model: "gpt-5-nano".into(),
            },
            session,
            tools: Vec::new(),
            thinking_level: ThinkingLevel::Minimal,
            system_prompt: Some("System context.".into()),
        })
        .expect("auth file should construct live OpenAI runtime when env is absent");

    assert_eq!(runtime.model(), &model_id("openai", "gpt-5-nano"));
    assert_eq!(runtime.thinking_level(), ThinkingLevel::Minimal);
    assert_eq!(runtime.system_prompt(), Some("System context."));
}

#[test]
fn unknown_model_returns_typed_error_before_provider_call() {
    let env = PanickingEnv::on(["OPENAI_API_KEY", "OPENAI_BASE_URL"]);
    let factory = RuntimeFactory::new(&env, None);
    let session = session_store("unknown-model");

    let result = factory.create(RuntimeFactoryOptions {
        provider: ProviderSelection::LiveOpenAi {
            model: "unknown-model".into(),
        },
        session,
        tools: Vec::new(),
        thinking_level: ThinkingLevel::Medium,
        system_prompt: None,
    });
    let Err(error) = result else {
        panic!("unknown model should fail before provider auth is read");
    };

    let HeadlessError::ModelResolver(ModelResolverError::UnknownModel { model }) = error else {
        panic!("expected typed unknown model error, got {error:?}");
    };
    assert_eq!(model, model_id("openai", "unknown-model"));
    assert!(!env.was_read("OPENAI_API_KEY"));
    assert!(!env.was_read("OPENAI_BASE_URL"));
}

#[test]
fn unsupported_request_capability_fails_before_auth_env_is_read() {
    let env = PanickingEnv::on(["OPENAI_API_KEY", "OPENAI_BASE_URL"]);
    let factory = RuntimeFactory::new(&env, None);
    let session = session_store("unsupported-capability");

    let result = factory.create(RuntimeFactoryOptions {
        provider: ProviderSelection::LiveOpenAi {
            model: "text-embedding-3-small".into(),
        },
        session,
        tools: vec![Box::new(pi_tools::ReadTool)],
        thinking_level: ThinkingLevel::Off,
        system_prompt: None,
    });
    let Err(error) = result else {
        panic!("unsupported tools should fail before provider auth is read");
    };

    let HeadlessError::ModelResolver(ModelResolverError::UnsupportedCapability {
        model,
        capability,
    }) = error
    else {
        panic!("expected typed unsupported capability error, got {error:?}");
    };
    assert_eq!(model, model_id("openai", "text-embedding-3-small"));
    assert_eq!(capability, pi_model_resolver::RequiredCapability::Tools);
    assert!(!env.was_read("OPENAI_API_KEY"));
    assert!(!env.was_read("OPENAI_BASE_URL"));
}

#[test]
fn unsupported_thinking_fails_before_auth_env_is_read() {
    let env = PanickingEnv::on(["OPENAI_API_KEY", "OPENAI_BASE_URL"]);
    let factory = RuntimeFactory::new(&env, None);
    let session = session_store("unsupported-thinking");

    let result = factory.create(RuntimeFactoryOptions {
        provider: ProviderSelection::LiveOpenAi {
            model: "text-embedding-3-small".into(),
        },
        session,
        tools: Vec::new(),
        thinking_level: ThinkingLevel::Low,
        system_prompt: None,
    });
    let Err(error) = result else {
        panic!("unsupported thinking should fail before provider auth is read");
    };

    let HeadlessError::ModelResolver(ModelResolverError::UnsupportedCapability {
        model,
        capability,
    }) = error
    else {
        panic!("expected typed unsupported capability error, got {error:?}");
    };
    assert_eq!(model, model_id("openai", "text-embedding-3-small"));
    assert_eq!(capability, pi_model_resolver::RequiredCapability::Thinking);
    assert!(!env.was_read("OPENAI_API_KEY"));
    assert!(!env.was_read("OPENAI_BASE_URL"));
}

fn session_store(name: &str) -> SessionStore {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}.jsonl"));
    let _ = std::fs::remove_file(&path);

    SessionStore::create(
        path,
        SessionHeader {
            version: Some(2),
            id: name.into(),
            timestamp: "1970-01-01T00:00:00.000Z".into(),
            cwd: std::env::current_dir()
                .expect("cwd should be available")
                .to_string_lossy()
                .into_owned(),
            parent_session: None,
        },
    )
    .expect("test session should be created")
}

fn model_id(provider: &str, id: &str) -> ModelId {
    ModelId {
        provider: ProviderId(provider.into()),
        id: id.into(),
    }
}

#[derive(Default)]
struct PanickingEnv {
    panic_on: BTreeSet<String>,
    reads: RefCell<Vec<String>>,
}

impl PanickingEnv {
    fn on(names: impl IntoIterator<Item = &'static str>) -> Self {
        Self {
            panic_on: names.into_iter().map(str::to_owned).collect(),
            reads: RefCell::default(),
        }
    }

    fn was_read(&self, name: &str) -> bool {
        self.reads.borrow().iter().any(|read| read == name)
    }
}

impl EnvProvider for PanickingEnv {
    fn get(&self, name: &str) -> Option<String> {
        self.reads.borrow_mut().push(name.into());
        assert!(
            !self.panic_on.contains(name),
            "unexpected env read for {name}"
        );
        None
    }
}
