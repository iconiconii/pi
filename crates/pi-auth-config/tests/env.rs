use std::collections::BTreeMap;

use pi_auth_config::{AuthConfigError, OpenAiAuth, OpenAiAuthFileEntry, SecretString};
use url::Url;

#[test]
fn openai_auth_errors_when_api_key_is_missing() {
    let env: BTreeMap<&str, &str> = BTreeMap::new();

    let err = OpenAiAuth::from_env(&env).unwrap_err();

    assert_eq!(
        err,
        AuthConfigError::MissingEnv {
            name: "OPENAI_API_KEY"
        }
    );
    assert_eq!(
        err.to_string(),
        "missing required environment variable OPENAI_API_KEY"
    );
}

#[test]
fn openai_auth_errors_when_api_key_is_blank() {
    for api_key in ["", "   ", "\t\n"] {
        let env = BTreeMap::from([("OPENAI_API_KEY", api_key)]);

        let err = OpenAiAuth::from_env(&env).unwrap_err();

        assert_eq!(
            err,
            AuthConfigError::MissingEnv {
                name: "OPENAI_API_KEY"
            }
        );
    }
}

#[test]
fn openai_auth_reads_api_key_from_env() {
    let env = BTreeMap::from([("OPENAI_API_KEY", "sk-test-key")]);

    let auth = OpenAiAuth::from_env(&env).unwrap();

    assert_eq!(auth.api_key.as_str(), "sk-test-key");
    assert_eq!(auth.base_url, None);
}

#[test]
fn openai_auth_reads_optional_base_url_from_env() {
    let env = BTreeMap::from([
        ("OPENAI_API_KEY", "sk-test-key"),
        ("OPENAI_BASE_URL", "https://api.example.test/v1/"),
    ]);

    let auth = OpenAiAuth::from_env(&env).unwrap();

    assert_eq!(auth.api_key.as_str(), "sk-test-key");
    assert_eq!(
        auth.base_url.unwrap().as_str(),
        "https://api.example.test/v1/"
    );
}

#[test]
fn secret_values_are_redacted_from_output() {
    let secret = SecretString::new("sk-test-key");
    assert_eq!(secret.as_str(), "sk-test-key");
    assert_eq!(secret.to_string(), "<redacted>");
    assert_eq!(format!("{secret:?}"), "<redacted>");

    let env = BTreeMap::from([
        ("OPENAI_API_KEY", "sk-test-key"),
        ("OPENAI_BASE_URL", "not a url"),
    ]);
    let err = OpenAiAuth::from_env(&env).unwrap_err();

    assert!(!format!("{err:?}").contains("sk-test-key"));
    assert!(!err.to_string().contains("sk-test-key"));
}

#[test]
fn from_sources_uses_file_key_when_env_missing() {
    let env: BTreeMap<&str, &str> = BTreeMap::new();
    let file = OpenAiAuthFileEntry {
        api_key: SecretString::new("sk-file-key"),
        base_url: Some(Url::parse("https://api.file.test/v1").unwrap()),
    };

    let auth = OpenAiAuth::from_sources(&env, Some(file)).unwrap();

    assert_eq!(auth.api_key.as_str(), "sk-file-key");
    assert_eq!(
        auth.base_url.as_ref().unwrap().as_str(),
        "https://api.file.test/v1"
    );
}

#[test]
fn from_sources_env_key_wins_over_file_key() {
    let env = BTreeMap::from([("OPENAI_API_KEY", "sk-env-key")]);
    let file = OpenAiAuthFileEntry {
        api_key: SecretString::new("sk-file-key"),
        base_url: None,
    };

    let auth = OpenAiAuth::from_sources(&env, Some(file)).unwrap();

    assert_eq!(auth.api_key.as_str(), "sk-env-key");
}

#[test]
fn from_sources_env_base_url_wins_over_file_base_url() {
    let env = BTreeMap::from([
        ("OPENAI_API_KEY", "sk-env-key"),
        ("OPENAI_BASE_URL", "https://api.env.test/v1"),
    ]);
    let file = OpenAiAuthFileEntry {
        api_key: SecretString::new("sk-file-key"),
        base_url: Some(Url::parse("https://api.file.test/v1").unwrap()),
    };

    let auth = OpenAiAuth::from_sources(&env, Some(file)).unwrap();

    assert_eq!(auth.api_key.as_str(), "sk-env-key");
    assert_eq!(
        auth.base_url.as_ref().unwrap().as_str(),
        "https://api.env.test/v1"
    );
}
