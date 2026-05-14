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
fn loads_compaction_settings_subset() {
    let temp = tempdir().unwrap();
    let settings_path = temp.path().join("settings.json");
    fs::write(
        &settings_path,
        r#"{
  "compaction": {
    "enabled": false,
    "reserveTokens": 1000,
    "keepRecentTokens": 2000
  }
}"#,
    )
    .unwrap();

    let settings = SettingsFile::load(&settings_path).unwrap();

    assert_eq!(settings.headless.compaction.enabled, Some(false));
    assert_eq!(settings.headless.compaction.reserve_tokens, Some(1000));
    assert_eq!(settings.headless.compaction.keep_recent_tokens, Some(2000));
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

#[test]
fn update_default_model_creates_settings_file() {
    let temp = tempfile::tempdir().unwrap();
    let settings_path = temp.path().join("settings.json");

    SettingsFile::update_defaults(&settings_path, Some("openai"), Some("gpt-5")).unwrap();
    let settings = SettingsFile::load(&settings_path).unwrap();

    assert_eq!(
        settings.headless.default_provider.as_deref(),
        Some("openai")
    );
    assert_eq!(settings.headless.default_model.as_deref(), Some("gpt-5"));
}

#[test]
fn update_default_model_preserves_unrelated_settings() {
    let temp = tempfile::tempdir().unwrap();
    let settings_path = temp.path().join("settings.json");
    std::fs::write(
        &settings_path,
        r#"{"theme":"dark","sessionDir":"/tmp/sessions","defaultProvider":"openai","defaultModel":"gpt-5-mini"}"#,
    )
    .unwrap();

    SettingsFile::update_defaults(&settings_path, Some("openai"), Some("gpt-5")).unwrap();
    let raw: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&settings_path).unwrap()).unwrap();

    assert_eq!(raw["theme"], "dark");
    assert_eq!(raw["sessionDir"], "/tmp/sessions");
    assert_eq!(raw["defaultProvider"], "openai");
    assert_eq!(raw["defaultModel"], "gpt-5");
}

#[test]
fn clear_default_model_removes_default_keys_only() {
    let temp = tempfile::tempdir().unwrap();
    let settings_path = temp.path().join("settings.json");
    std::fs::write(
        &settings_path,
        r#"{"theme":"dark","defaultProvider":"openai","defaultModel":"gpt-5"}"#,
    )
    .unwrap();

    SettingsFile::update_defaults(&settings_path, None, None).unwrap();
    let raw: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&settings_path).unwrap()).unwrap();

    assert_eq!(raw["theme"], "dark");
    assert!(raw.get("defaultProvider").is_none());
    assert!(raw.get("defaultModel").is_none());
}

#[test]
fn update_default_model_trims_values_and_removes_empty_values() {
    let temp = tempfile::tempdir().unwrap();
    let settings_path = temp.path().join("settings.json");

    SettingsFile::update_defaults(&settings_path, Some(" openai "), Some("   ")).unwrap();
    let raw: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&settings_path).unwrap()).unwrap();

    assert_eq!(raw["defaultProvider"], "openai");
    assert!(raw.get("defaultModel").is_none());
}

#[test]
fn update_default_model_returns_parse_settings_for_malformed_json() {
    let temp = tempfile::tempdir().unwrap();
    let settings_path = temp.path().join("settings.json");
    std::fs::write(&settings_path, "{ not json").unwrap();

    let err =
        SettingsFile::update_defaults(&settings_path, Some("openai"), Some("gpt-5")).unwrap_err();

    assert!(matches!(err, AppConfigError::ParseSettings { .. }));
    assert_eq!(err.to_string(), "failed to parse settings file");
}

#[test]
fn update_default_model_preserves_nested_unknown_settings() {
    let temp = tempfile::tempdir().unwrap();
    let settings_path = temp.path().join("settings.json");
    std::fs::write(
        &settings_path,
        r#"{"tools":{"enabled":["shell","web"],"limits":{"writes":3}},"profiles":[{"name":"default"}],"defaultModel":"old"}"#,
    )
    .unwrap();

    SettingsFile::update_defaults(&settings_path, Some(" openai "), Some("gpt-5")).unwrap();
    let raw: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&settings_path).unwrap()).unwrap();

    assert_eq!(raw["tools"]["enabled"][0], "shell");
    assert_eq!(raw["tools"]["limits"]["writes"], 3);
    assert_eq!(raw["profiles"][0]["name"], "default");
    assert_eq!(raw["defaultProvider"], "openai");
    assert_eq!(raw["defaultModel"], "gpt-5");
}

#[test]
fn update_default_model_preserves_unrelated_known_field_with_unexpected_type() {
    let temp = tempfile::tempdir().unwrap();
    let settings_path = temp.path().join("settings.json");
    std::fs::write(
        &settings_path,
        r#"{"sessionDir":[],"defaultThinkingLevel":1,"defaultModel":["bad"]}"#,
    )
    .unwrap();

    SettingsFile::update_defaults(&settings_path, Some("openai"), Some("gpt-5")).unwrap();
    let raw: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&settings_path).unwrap()).unwrap();

    assert_eq!(raw["sessionDir"], serde_json::json!([]));
    assert_eq!(raw["defaultThinkingLevel"], 1);
    assert_eq!(raw["defaultProvider"], "openai");
    assert_eq!(raw["defaultModel"], "gpt-5");
}

#[test]
fn update_default_model_returns_parse_settings_for_non_object_json() {
    let temp = tempfile::tempdir().unwrap();
    let settings_path = temp.path().join("settings.json");
    std::fs::write(&settings_path, "[]").unwrap();

    let err =
        SettingsFile::update_defaults(&settings_path, Some("openai"), Some("gpt-5")).unwrap_err();

    assert!(matches!(err, AppConfigError::ParseSettings { .. }));
    assert_eq!(err.to_string(), "failed to parse settings file");
}
