use std::fs;

use pi_app_config::{AppConfigError, AuthFile, AuthFileCredential};
use tempfile::tempdir;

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
