use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use pi_app_config::{AppConfigError, PathEnv, SettingsFile};
use tempfile::tempdir;

#[test]
fn missing_settings_file_returns_defaults() {
    let temp = tempdir().unwrap();
    let settings_path = temp.path().join("missing-settings.json");

    let settings = SettingsFile::load(&settings_path).unwrap();

    assert_eq!(settings.headless.default_provider, None);
    assert_eq!(settings.headless.default_model, None);
    assert_eq!(settings.headless.default_thinking_level, None);
    assert_eq!(settings.headless.session_dir, None);
}

#[test]
fn loads_phase_three_settings_fields() {
    let temp = tempdir().unwrap();
    let settings_path = temp.path().join("settings.json");
    fs::write(
        &settings_path,
        r#"{
  "defaultProvider": "openai",
  "defaultModel": "gpt-5",
  "defaultThinkingLevel": "medium",
  "sessionDir": "/tmp/pi-sessions"
}"#,
    )
    .unwrap();

    let settings = SettingsFile::load(&settings_path).unwrap();

    assert_eq!(
        settings.headless.default_provider.as_deref(),
        Some("openai")
    );
    assert_eq!(settings.headless.default_model.as_deref(), Some("gpt-5"));
    assert_eq!(
        settings.headless.default_thinking_level.as_deref(),
        Some("medium")
    );
    assert_eq!(
        settings.headless.session_dir.as_deref(),
        Some(Path::new("/tmp/pi-sessions"))
    );
}

#[test]
fn load_with_env_expands_session_dir_tilde_from_injected_home() {
    let temp = tempdir().unwrap();
    let settings_path = temp.path().join("settings.json");
    fs::write(
        &settings_path,
        r#"{
  "sessionDir": "~/pi-sessions"
}"#,
    )
    .unwrap();
    let env = PathEnv::from_map(BTreeMap::from([("HOME", "/tmp/injected-home")]));

    let settings = SettingsFile::load_with_env(&settings_path, &env).unwrap();

    assert_eq!(
        settings.headless.session_dir.as_deref(),
        Some(Path::new("/tmp/injected-home/pi-sessions"))
    );
}

#[test]
fn malformed_json_errors_without_panic() {
    let temp = tempdir().unwrap();
    let settings_path = temp.path().join("settings.json");
    fs::write(&settings_path, "{ not json").unwrap();

    let err = SettingsFile::load(&settings_path).unwrap_err();

    assert!(matches!(err, AppConfigError::ParseSettings { .. }));
    assert_eq!(err.to_string(), "failed to parse settings file");
}
