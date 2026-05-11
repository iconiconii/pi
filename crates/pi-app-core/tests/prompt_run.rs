use std::{collections::BTreeMap, fs};

use pi_ai_types::model::{ProviderId, ThinkingLevel};
use pi_app_config::PathEnv;
use pi_app_core::{
    CoreConfig, CoreConfigOptions, CoreMockArg, CoreProviderArg, PromptRunOptions,
    SessionSelection, prepare_prompt_run,
};

#[test]
fn mock_provider_builds_without_openai_auth() {
    let fixture = CoreFixture::new();
    let config = fixture.config();

    let prepared = prepare_prompt_run(
        &config,
        PromptRunOptions {
            mock: Some(CoreMockArg::OpenAiText),
            ..CoreFixture::prompt_options()
        },
        &BTreeMap::<String, String>::new(),
    )
    .expect("prepare mock run");

    assert_eq!(
        prepared.runtime.model().provider,
        ProviderId("openai-text".into())
    );
    assert_eq!(prepared.runtime.model().id, "openai-text");
}

#[test]
fn live_provider_requires_model_or_settings_or_env_model() {
    let fixture = CoreFixture::new();
    let config = fixture.config();

    let result = prepare_prompt_run(
        &config,
        PromptRunOptions {
            provider: Some(CoreProviderArg::OpenAi),
            ..CoreFixture::prompt_options()
        },
        &BTreeMap::<String, String>::new(),
    );
    let Err(error) = result else {
        panic!("live provider without model should fail");
    };

    assert!(error.to_string().contains("missing --model"));
}

#[test]
fn tool_policy_returns_builtin_names_in_order() {
    let fixture = CoreFixture::new();
    let config = fixture.config();

    let prepared = prepare_prompt_run(
        &config,
        PromptRunOptions {
            mock: Some(CoreMockArg::OpenAiText),
            tool_allowlist: Some(vec!["bash".into(), "read".into()]),
            ..CoreFixture::prompt_options()
        },
        &BTreeMap::<String, String>::new(),
    )
    .expect("prepare mock run");

    assert_eq!(prepared.tool_names, vec!["read", "bash"]);
}

#[test]
fn no_session_creates_ephemeral_session() {
    let fixture = CoreFixture::new();
    let config = fixture.config();

    let prepared = prepare_prompt_run(
        &config,
        PromptRunOptions {
            mock: Some(CoreMockArg::OpenAiText),
            session_selection: SessionSelection::NoSession,
            ..CoreFixture::prompt_options()
        },
        &BTreeMap::<String, String>::new(),
    )
    .expect("prepare mock run");

    assert!(prepared.ephemeral);
    assert!(prepared.session_path.is_none());
}

#[test]
fn selected_tool_names_reach_system_prompt() {
    let fixture = CoreFixture::new();
    let config = fixture.config();

    let prepared = prepare_prompt_run(
        &config,
        PromptRunOptions {
            mock: Some(CoreMockArg::OpenAiText),
            tool_allowlist: Some(vec!["read".into()]),
            ..CoreFixture::prompt_options()
        },
        &BTreeMap::<String, String>::new(),
    )
    .expect("prepare mock run");

    assert!(prepared.system_prompt.contains("- read"));
    assert!(!prepared.system_prompt.contains("- write"));
}

struct CoreFixture {
    temp: tempfile::TempDir,
}

impl CoreFixture {
    fn new() -> Self {
        let temp = tempfile::tempdir().expect("create temp dir");
        fs::create_dir(temp.path().join("agent")).expect("create agent dir");
        fs::create_dir(temp.path().join("project")).expect("create project dir");
        Self { temp }
    }

    fn config(&self) -> CoreConfig {
        CoreConfig::load(CoreConfigOptions {
            cwd: Some(self.temp.path().join("project")),
            session_dir: None,
            path_env: PathEnv::from_map([
                ("HOME", self.temp.path().to_string_lossy()),
                (
                    "PI_CODING_AGENT_DIR",
                    self.temp.path().join("agent").to_string_lossy(),
                ),
            ]),
        })
        .expect("load config")
    }

    fn prompt_options() -> PromptRunOptions {
        PromptRunOptions {
            provider: None,
            mock: None,
            model: None,
            session_selection: SessionSelection::New,
            no_context_files: true,
            no_tools: false,
            no_builtin_tools: false,
            tool_allowlist: None,
            system_prompt: None,
            append_system_prompt: Vec::new(),
            thinking_level: ThinkingLevel::Medium,
        }
    }
}
