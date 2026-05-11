use std::fs;

use pi_app_config::{AppConfigError, AuthFile, AuthFileCredential};
use tempfile::tempdir;
use url::Url;

#[test]
fn missing_auth_file_returns_no_openai_entry() {
    let temp = tempdir().unwrap();
    let auth_path = temp.path().join("missing-auth.json");

    let auth_file = AuthFile::load(&auth_path).unwrap();

    assert_eq!(auth_file.openai(), None);
}

#[test]
fn loads_openai_api_key_and_base_url() {
    let temp = tempdir().unwrap();
    let auth_path = temp.path().join("auth.json");
    fs::write(
        &auth_path,
        r#"{
  "openai": {
    "type": "api_key",
    "key": "sk-file-secret",
    "baseUrl": "https://api.example.test/v1"
  }
}"#,
    )
    .unwrap();

    let auth_file = AuthFile::load(&auth_path).unwrap();

    let Some(AuthFileCredential::ApiKey(openai)) = auth_file.openai() else {
        panic!("expected OpenAI API key credential");
    };
    assert_eq!(openai.api_key.as_str(), "sk-file-secret");
    assert_eq!(
        openai.base_url.as_ref().unwrap().as_str(),
        "https://api.example.test/v1"
    );
}

#[test]
fn unsupported_auth_credential_is_ignored() {
    let temp = tempdir().unwrap();
    let auth_path = temp.path().join("auth.json");
    fs::write(
        &auth_path,
        r#"{
  "openai": {
    "type": "oauth",
    "key": "sk-file-secret"
  }
}"#,
    )
    .unwrap();

    let auth_file = AuthFile::load(&auth_path).unwrap();

    assert_eq!(auth_file.openai(), None);
}

#[test]
fn invalid_openai_base_url_returns_typed_error_without_secret_leak() {
    let temp = tempdir().unwrap();
    let auth_path = temp.path().join("auth.json");
    fs::write(
        &auth_path,
        r#"{
  "openai": {
    "type": "api_key",
    "key": "sk-file-secret",
    "baseUrl": "not a url"
  }
}"#,
    )
    .unwrap();

    let err = AuthFile::load(&auth_path).unwrap_err();

    assert!(matches!(err, AppConfigError::InvalidAuthBaseUrl { .. }));
    assert!(!err.to_string().contains("sk-file-secret"));
    assert!(!format!("{err:?}").contains("sk-file-secret"));
    let source = std::error::Error::source(&err).map(ToString::to_string);
    assert!(!source.is_some_and(|source| source.contains("sk-file-secret")));
}

#[test]
fn malformed_json_returns_typed_error() {
    let temp = tempdir().unwrap();
    let auth_path = temp.path().join("auth.json");
    fs::write(&auth_path, "{ not json").unwrap();

    let err = AuthFile::load(&auth_path).unwrap_err();

    assert!(matches!(err, AppConfigError::ParseAuthFile { .. }));
    assert_eq!(err.to_string(), "failed to parse auth file");
}

#[test]
fn malformed_auth_json_does_not_leak_secret_in_error_debug() {
    let temp = tempdir().unwrap();
    let auth_path = temp.path().join("auth.json");
    fs::write(&auth_path, r#"{"openai":"sk-file-secret"}"#).unwrap();

    let err = AuthFile::load(&auth_path).unwrap_err();

    assert!(matches!(err, AppConfigError::ParseAuthFile { .. }));
    assert!(!err.to_string().contains("sk-file-secret"));
    assert!(!format!("{err:?}").contains("sk-file-secret"));
    let source = std::error::Error::source(&err).map(ToString::to_string);
    assert!(!source.is_some_and(|source| source.contains("sk-file-secret")));
}

#[test]
fn secret_not_present_in_display_or_debug_output_for_errors() {
    let temp = tempdir().unwrap();
    let auth_path = temp.path().join("auth.json");
    fs::write(
        &auth_path,
        r#"{
  "openai": {
    "type": "api_key",
    "key": "sk-file-secret",
    "baseUrl": "not a url"
  }
}"#,
    )
    .unwrap();

    let err = AuthFile::load(&auth_path).unwrap_err();

    assert!(!err.to_string().contains("sk-file-secret"));
    assert!(!format!("{err:?}").contains("sk-file-secret"));
}

#[test]
fn save_openai_api_key_creates_auth_file_and_reloads() {
    let temp = tempdir().unwrap();
    let auth_path = temp.path().join("nested").join("auth.json");

    AuthFile::save_openai_api_key(&auth_path, "sk-phase5d-secret", None).unwrap();
    let loaded = AuthFile::load(&auth_path).unwrap();

    let Some(AuthFileCredential::ApiKey(openai)) = loaded.openai() else {
        panic!("expected saved OpenAI credential");
    };
    assert_eq!(openai.api_key.as_str(), "sk-phase5d-secret");
    assert_eq!(openai.base_url, None);
}

#[test]
fn save_openai_api_key_serializes_base_url() {
    let temp = tempdir().unwrap();
    let auth_path = temp.path().join("auth.json");
    let base_url = Url::parse("https://api.example.test/v1").unwrap();

    AuthFile::save_openai_api_key(&auth_path, "sk-openai-secret", Some(base_url)).unwrap();
    let raw: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&auth_path).unwrap()).unwrap();

    assert_eq!(raw["openai"]["baseUrl"], "https://api.example.test/v1");
}

#[test]
fn save_openai_api_key_preserves_unrelated_provider_entries() {
    let temp = tempdir().unwrap();
    let auth_path = temp.path().join("auth.json");
    fs::write(
        &auth_path,
        r#"{"anthropic":{"type":"api_key","key":"sk-ant-secret"},"custom":{"x":1}}"#,
    )
    .unwrap();

    AuthFile::save_openai_api_key(&auth_path, "sk-openai-secret", None).unwrap();
    let raw: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&auth_path).unwrap()).unwrap();

    assert_eq!(raw["anthropic"]["key"], "sk-ant-secret");
    assert_eq!(raw["custom"]["x"], 1);
    assert_eq!(raw["openai"]["type"], "api_key");
    assert_eq!(raw["openai"]["key"], "sk-openai-secret");
}

#[test]
fn remove_openai_credential_preserves_other_entries() {
    let temp = tempdir().unwrap();
    let auth_path = temp.path().join("auth.json");
    fs::write(
        &auth_path,
        r#"{"openai":{"type":"api_key","key":"sk-openai-secret"},"other":{"type":"api_key","key":"keep"}}"#,
    )
    .unwrap();

    AuthFile::remove_openai(&auth_path).unwrap();
    let raw: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&auth_path).unwrap()).unwrap();

    assert!(raw.get("openai").is_none());
    assert_eq!(raw["other"]["key"], "keep");
}

#[test]
fn malformed_auth_json_during_save_does_not_leak_secret() {
    let temp = tempdir().unwrap();
    let auth_path = temp.path().join("auth.json");
    fs::write(&auth_path, "{ not json").unwrap();

    let err = AuthFile::save_openai_api_key(&auth_path, "sk-phase5d-secret", None).unwrap_err();

    assert!(matches!(err, AppConfigError::ParseAuthFile { .. }));
    assert!(!err.to_string().contains("sk-phase5d-secret"));
    assert!(!format!("{err:?}").contains("sk-phase5d-secret"));
}

#[test]
fn auth_write_errors_do_not_leak_secret() {
    let temp = tempdir().unwrap();
    let parent_file = temp.path().join("auth-parent");
    fs::write(&parent_file, "not a directory").unwrap();
    let auth_path = parent_file.join("auth.json");

    let err = AuthFile::save_openai_api_key(&auth_path, "sk-phase5d-secret", None).unwrap_err();

    assert!(matches!(err, AppConfigError::CreateConfigDirectory { .. }));
    assert!(!err.to_string().contains("sk-phase5d-secret"));
    assert!(!format!("{err:?}").contains("sk-phase5d-secret"));
}

#[cfg(unix)]
#[test]
fn auth_temp_write_errors_do_not_leak_secret() {
    use std::os::unix::fs::PermissionsExt;

    let temp = tempdir().unwrap();
    let auth_dir = temp.path().join("auth-dir");
    fs::create_dir(&auth_dir).unwrap();
    fs::set_permissions(&auth_dir, fs::Permissions::from_mode(0o500)).unwrap();
    let auth_path = auth_dir.join("auth.json");

    let err = AuthFile::save_openai_api_key(&auth_path, "sk-phase5d-secret", None).unwrap_err();

    fs::set_permissions(&auth_dir, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(matches!(err, AppConfigError::WriteConfigFile { .. }));
    assert!(!err.to_string().contains("sk-phase5d-secret"));
    assert!(!format!("{err:?}").contains("sk-phase5d-secret"));
}

#[cfg(unix)]
#[test]
fn save_openai_api_key_writes_auth_file_with_owner_only_permissions() {
    use std::os::unix::fs::PermissionsExt;

    let temp = tempdir().unwrap();
    let auth_path = temp.path().join("auth.json");

    AuthFile::save_openai_api_key(&auth_path, "sk-openai-secret", None).unwrap();

    let mode = fs::metadata(&auth_path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
}
