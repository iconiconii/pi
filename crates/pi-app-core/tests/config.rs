use std::fs;

use pi_app_config::{HeadlessSettings, PathEnv};
use pi_app_core::{CoreConfig, CoreConfigOptions};

#[test]
fn loads_cwd_from_explicit_option() {
    let fixture = ConfigFixture::new();
    let cwd = fixture.temp.path().join("project");
    fs::create_dir(&cwd).expect("create cwd");

    let config = CoreConfig::load(CoreConfigOptions {
        cwd: Some(cwd.clone()),
        session_dir: None,
        path_env: fixture.path_env(),
    })
    .expect("load config");

    assert_eq!(config.cwd, cwd.canonicalize().unwrap());
}

#[test]
fn loads_agent_paths_from_env() {
    let fixture = ConfigFixture::new();

    let config = CoreConfig::load(CoreConfigOptions {
        cwd: Some(fixture.temp.path().to_path_buf()),
        session_dir: None,
        path_env: fixture.path_env(),
    })
    .expect("load config");

    assert_eq!(config.paths.agent_dir(), fixture.agent_dir());
    assert_eq!(
        config.paths.settings_path(),
        &fixture.agent_dir().join("settings.json")
    );
    assert_eq!(
        config.paths.auth_path(),
        &fixture.agent_dir().join("auth.json")
    );
}

#[test]
fn exposes_settings_auth_and_session_dir() {
    let fixture = ConfigFixture::new();
    let configured_sessions = fixture.temp.path().join("configured-sessions");
    fs::write(
        fixture.agent_dir().join("settings.json"),
        format!(
            r#"{{
                "defaultProvider": "openai",
                "defaultModel": "gpt-5",
                "sessionDir": "{}"
            }}"#,
            configured_sessions.display()
        ),
    )
    .expect("write settings");
    fs::write(
        fixture.agent_dir().join("auth.json"),
        r#"{"openai":{"type":"api_key","key":"sk-file-secret"}}"#,
    )
    .expect("write auth");

    let config = CoreConfig::load(CoreConfigOptions {
        cwd: Some(fixture.temp.path().to_path_buf()),
        session_dir: None,
        path_env: fixture.path_env(),
    })
    .expect("load config");

    assert_eq!(config.settings.default_provider.as_deref(), Some("openai"));
    assert_eq!(config.settings.default_model.as_deref(), Some("gpt-5"));
    assert_eq!(config.session_dir, configured_sessions);
    assert!(config.openai_auth_file.is_some());
}

#[test]
fn explicit_session_dir_overrides_settings() {
    let fixture = ConfigFixture::new();
    let configured_sessions = fixture.temp.path().join("configured-sessions");
    let explicit_sessions = fixture.temp.path().join("explicit-sessions");
    fs::write(
        fixture.agent_dir().join("settings.json"),
        format!(r#"{{"sessionDir":"{}"}}"#, configured_sessions.display()),
    )
    .expect("write settings");

    let config = CoreConfig::load(CoreConfigOptions {
        cwd: Some(fixture.temp.path().to_path_buf()),
        session_dir: Some(explicit_sessions.clone()),
        path_env: fixture.path_env(),
    })
    .expect("load config");

    assert_eq!(config.session_dir, explicit_sessions);
}

#[test]
fn missing_settings_file_uses_defaults() {
    let fixture = ConfigFixture::new();

    let config = CoreConfig::load(CoreConfigOptions {
        cwd: Some(fixture.temp.path().to_path_buf()),
        session_dir: None,
        path_env: fixture.path_env(),
    })
    .expect("load config");

    assert_eq!(config.settings, HeadlessSettings::default());
    assert_eq!(config.session_dir, fixture.agent_dir().join("sessions"));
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

    fn agent_dir(&self) -> std::path::PathBuf {
        self.temp.path().join("agent")
    }

    fn path_env(&self) -> PathEnv {
        PathEnv::from_map([
            ("HOME", self.temp.path().to_string_lossy()),
            ("PI_CODING_AGENT_DIR", self.agent_dir().to_string_lossy()),
        ])
    }
}
