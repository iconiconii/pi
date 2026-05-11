use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use pi_app_config::{AuthFile, PathEnv, SettingsFile};
use pi_app_core::{
    AppCoreError, CoreAuthSource, CoreConfig, CoreConfigOptions, OPENAI_SETUP_DEFAULT_MODEL,
    list_provider_setup_rows, logout_provider, persist_default_model_for_provider,
    save_provider_api_key,
};

#[test]
fn provider_setup_reports_env_auth_before_stored_auth() {
    let fixture = ConfigFixture::new();
    AuthFile::save_openai_api_key(
        fixture.agent_dir().join("auth.json"),
        "sk-file-secret",
        None,
    )
    .expect("save auth");
    let config = fixture.load_config();
    let env = BTreeMap::from([("OPENAI_API_KEY", "sk-env-secret")]);

    let rows = list_provider_setup_rows(&config, &env).expect("list provider setup rows");

    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].provider_id, "openai");
    assert_eq!(
        rows[0].selected_auth_source,
        Some(CoreAuthSource::Environment)
    );
    assert!(rows[0].stored_auth_present);
    assert!(rows[0].env_auth_present);
    assert_eq!(
        rows[0].default_model_id.as_deref(),
        Some(OPENAI_SETUP_DEFAULT_MODEL)
    );
    assert_eq!(rows[0].prompt_model_count, 3);
}

#[test]
fn provider_setup_reports_stored_auth_when_env_absent() {
    let fixture = ConfigFixture::new();
    AuthFile::save_openai_api_key(
        fixture.agent_dir().join("auth.json"),
        "sk-file-secret",
        None,
    )
    .expect("save auth");
    let config = fixture.load_config();
    let env = BTreeMap::<&str, &str>::new();

    let rows = list_provider_setup_rows(&config, &env).expect("list provider setup rows");

    assert_eq!(rows[0].selected_auth_source, Some(CoreAuthSource::AuthFile));
    assert!(rows[0].stored_auth_present);
    assert!(!rows[0].env_auth_present);
}

#[test]
fn provider_setup_ignores_default_model_from_non_openai_provider() {
    let fixture = ConfigFixture::new();
    SettingsFile::update_defaults(
        fixture.agent_dir().join("settings.json"),
        Some("anthropic"),
        Some("gpt-5-mini"),
    )
    .expect("write settings");
    let config = fixture.load_config();
    let env = BTreeMap::<&str, &str>::new();

    let rows = list_provider_setup_rows(&config, &env).expect("list provider setup rows");

    assert_eq!(
        rows[0].default_model_id.as_deref(),
        Some(OPENAI_SETUP_DEFAULT_MODEL)
    );
}

#[test]
fn save_openai_api_key_persists_auth_and_default_model() {
    let fixture = ConfigFixture::new();
    let config = fixture.load_config();

    save_provider_api_key(&config, "openai", "sk-phase5d-secret").expect("save api key");
    let reloaded = fixture.load_config();

    assert!(reloaded.openai_auth_file.is_some());
    assert_eq!(
        reloaded.settings.default_provider.as_deref(),
        Some("openai")
    );
    assert_eq!(
        reloaded.settings.default_model.as_deref(),
        Some(OPENAI_SETUP_DEFAULT_MODEL)
    );
}

#[test]
fn save_openai_api_key_preserves_existing_valid_openai_default_model() {
    let fixture = ConfigFixture::new();
    SettingsFile::update_defaults(
        fixture.agent_dir().join("settings.json"),
        Some("openai"),
        Some("gpt-5-mini"),
    )
    .expect("write settings");
    let config = fixture.load_config();

    save_provider_api_key(&config, "openai", "sk-phase5d-secret").expect("save api key");
    let reloaded = fixture.load_config();

    assert_eq!(
        reloaded.settings.default_provider.as_deref(),
        Some("openai")
    );
    assert_eq!(
        reloaded.settings.default_model.as_deref(),
        Some("gpt-5-mini")
    );
}

#[test]
fn logout_openai_removes_stored_auth_but_keeps_settings() {
    let fixture = ConfigFixture::new();
    AuthFile::save_openai_api_key(
        fixture.agent_dir().join("auth.json"),
        "sk-file-secret",
        None,
    )
    .expect("save auth");
    SettingsFile::update_defaults(
        fixture.agent_dir().join("settings.json"),
        Some("openai"),
        Some("gpt-5-mini"),
    )
    .expect("write settings");
    let config = fixture.load_config();

    logout_provider(&config, "openai").expect("logout");
    let reloaded = fixture.load_config();

    assert!(reloaded.openai_auth_file.is_none());
    assert_eq!(
        reloaded.settings.default_provider.as_deref(),
        Some("openai")
    );
    assert_eq!(
        reloaded.settings.default_model.as_deref(),
        Some("gpt-5-mini")
    );
}

#[test]
fn unsupported_provider_returns_typed_error() {
    let fixture = ConfigFixture::new();
    let config = fixture.load_config();
    let err = save_provider_api_key(&config, "anthropic", "sk-secret").unwrap_err();

    assert!(matches!(
        err,
        AppCoreError::UnsupportedProviderSetup { ref provider } if provider == "anthropic"
    ));
    assert!(!err.to_string().contains("sk-secret"));
    assert!(!format!("{err:?}").contains("sk-secret"));
}

#[test]
fn logout_unsupported_provider_returns_typed_error() {
    let fixture = ConfigFixture::new();
    let config = fixture.load_config();
    let err = logout_provider(&config, "anthropic").unwrap_err();

    assert!(matches!(
        err,
        AppCoreError::UnsupportedProviderSetup { ref provider } if provider == "anthropic"
    ));
}

#[test]
fn persist_default_model_for_unsupported_provider_returns_typed_error() {
    let fixture = ConfigFixture::new();
    let config = fixture.load_config();
    let err =
        persist_default_model_for_provider(&config, "anthropic", "claude-sonnet").unwrap_err();

    assert!(matches!(
        err,
        AppCoreError::UnsupportedProviderSetup { ref provider } if provider == "anthropic"
    ));
}

#[test]
fn empty_api_key_returns_typed_error_without_writing() {
    let fixture = ConfigFixture::new();
    let config = fixture.load_config();
    let err = save_provider_api_key(&config, "openai", "   ").unwrap_err();

    assert!(matches!(err, AppCoreError::EmptyApiKey));
    assert!(!fixture.agent_dir().join("auth.json").exists());
    assert!(!fixture.agent_dir().join("settings.json").exists());
}

#[test]
fn non_prompt_model_persistence_returns_typed_error() {
    let fixture = ConfigFixture::new();
    let config = fixture.load_config();
    let err = persist_default_model_for_provider(&config, "openai", "text-embedding-3-small")
        .unwrap_err();

    assert!(matches!(
        err,
        AppCoreError::ModelNotPromptCapable { ref provider, ref model }
            if provider == "openai" && model == "text-embedding-3-small"
    ));
    assert!(!err.to_string().contains("sk-phase5d-secret"));
    assert!(!format!("{err:?}").contains("sk-phase5d-secret"));
    assert!(!fixture.agent_dir().join("settings.json").exists());
}

#[test]
fn unknown_model_persistence_still_returns_resolver_error() {
    let fixture = ConfigFixture::new();
    let config = fixture.load_config();
    let err = persist_default_model_for_provider(&config, "openai", "unknown-model").unwrap_err();

    assert!(matches!(err, AppCoreError::ModelResolver(_)));
    assert!(!fixture.agent_dir().join("settings.json").exists());
}

#[test]
fn save_openai_api_key_does_not_persist_auth_when_settings_write_fails() {
    let fixture = ConfigFixture::new();
    let config = fixture.load_config();
    fs::create_dir(config.paths.settings_path()).expect("create settings path directory");

    let err = save_provider_api_key(&config, "openai", "sk-phase5d-secret").unwrap_err();

    assert!(matches!(err, AppCoreError::AppConfig(_)));
    assert!(!fixture.agent_dir().join("auth.json").exists());
    assert!(!err.to_string().contains("sk-phase5d-secret"));
    assert!(!format!("{err:?}").contains("sk-phase5d-secret"));
}

struct ConfigFixture {
    temp: tempfile::TempDir,
}

impl ConfigFixture {
    fn new() -> Self {
        let temp = tempfile::tempdir().expect("create temp dir");
        fs::create_dir(temp.path().join("agent")).expect("create agent dir");
        Self { temp }
    }

    fn agent_dir(&self) -> PathBuf {
        self.temp.path().join("agent")
    }

    fn path_env(&self) -> PathEnv {
        PathEnv::from_map([
            ("HOME", self.temp.path().to_string_lossy()),
            ("PI_CODING_AGENT_DIR", self.agent_dir().to_string_lossy()),
        ])
    }

    fn load_config(&self) -> CoreConfig {
        CoreConfig::load(CoreConfigOptions {
            cwd: Some(self.temp.path().to_path_buf()),
            session_dir: None,
            path_env: self.path_env(),
        })
        .expect("load config")
    }
}
