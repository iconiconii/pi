use std::collections::BTreeMap;
use std::fs;

use pi_app_config::PathEnv;
use pi_headless::{
    HeadlessWriter,
    config_check::{
        AuthDiagnosticSource, BaseUrlStatus, ConfigDiagnosticsOptions, collect_config_diagnostics,
        write_config_check_json, write_config_check_text,
    },
};
use tempfile::tempdir;

#[derive(Default)]
struct VecHeadlessWriter {
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

impl HeadlessWriter for VecHeadlessWriter {
    fn stdout(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        self.stdout.extend_from_slice(bytes);
        Ok(())
    }

    fn stderr(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        self.stderr.extend_from_slice(bytes);
        Ok(())
    }
}

#[test]
fn missing_auth_reports_missing_without_failing() {
    let fixture = ConfigFixture::new();
    let env = BTreeMap::<&str, &str>::new();

    let diagnostics = fixture.collect(&env);

    assert!(!diagnostics.openai_auth.present);
    assert_eq!(diagnostics.openai_auth.selected_source, None);
}

#[test]
fn env_auth_reports_environment_source() {
    let fixture = ConfigFixture::new();
    let env = BTreeMap::from([("OPENAI_API_KEY", "sk-env-secret")]);

    let diagnostics = fixture.collect(&env);

    assert!(diagnostics.openai_auth.present);
    assert_eq!(
        diagnostics.openai_auth.selected_source,
        Some(AuthDiagnosticSource::Environment)
    );
}

#[test]
fn auth_file_reports_auth_file_source() {
    let fixture = ConfigFixture::new();
    fixture.write_auth_file("sk-file-secret", None);
    let env = BTreeMap::<&str, &str>::new();

    let diagnostics = fixture.collect(&env);

    assert!(diagnostics.openai_auth.present);
    assert_eq!(
        diagnostics.openai_auth.selected_source,
        Some(AuthDiagnosticSource::AuthFile)
    );
}

#[test]
fn env_auth_wins_when_env_and_auth_file_are_present() {
    let fixture = ConfigFixture::new();
    fixture.write_auth_file("sk-file-secret", None);
    let env = BTreeMap::from([("OPENAI_API_KEY", "sk-env-secret")]);

    let diagnostics = fixture.collect(&env);

    assert_eq!(
        diagnostics.openai_auth.selected_source,
        Some(AuthDiagnosticSource::Environment)
    );
    assert_eq!(
        diagnostics.openai_auth.detected_sources,
        vec![
            AuthDiagnosticSource::Environment,
            AuthDiagnosticSource::AuthFile,
        ]
    );
}

#[test]
fn invalid_env_base_url_is_reported_without_failing() {
    let fixture = ConfigFixture::new();
    let env = BTreeMap::from([
        ("OPENAI_API_KEY", "sk-env-secret"),
        ("OPENAI_BASE_URL", "not a url"),
    ]);

    let diagnostics = fixture.collect(&env);

    assert_eq!(diagnostics.openai_base_url.status, BaseUrlStatus::Invalid);
    assert_eq!(
        diagnostics.openai_base_url.selected_source,
        Some(AuthDiagnosticSource::Environment)
    );
}

#[test]
fn config_check_outputs_do_not_leak_secret_values() {
    let fixture = ConfigFixture::new();
    fixture.write_auth_file("sk-file-secret", Some("https://api.file.test/v1"));
    let env = BTreeMap::from([
        ("OPENAI_API_KEY", "sk-env-secret"),
        ("OPENAI_BASE_URL", "https://api.env.test/v1"),
    ]);
    let diagnostics = fixture.collect(&env);

    let mut text_writer = VecHeadlessWriter::default();
    write_config_check_text(&mut text_writer, &diagnostics).unwrap();
    let text = String::from_utf8(text_writer.stdout).unwrap();

    let mut json_writer = VecHeadlessWriter::default();
    write_config_check_json(&mut json_writer, &diagnostics).unwrap();
    let json = String::from_utf8(json_writer.stdout).unwrap();

    for output in [text, json] {
        assert!(!output.contains("sk-env-secret"));
        assert!(!output.contains("sk-file-secret"));
    }
}

struct ConfigFixture {
    _temp: tempfile::TempDir,
    agent_dir: std::path::PathBuf,
    cwd: std::path::PathBuf,
}

impl ConfigFixture {
    fn new() -> Self {
        let temp = tempdir().unwrap();
        let agent_dir = temp.path().join("agent");
        let cwd = temp.path().join("repo");
        fs::create_dir_all(&agent_dir).unwrap();
        fs::create_dir_all(&cwd).unwrap();
        Self {
            _temp: temp,
            agent_dir,
            cwd,
        }
    }

    fn collect(&self, env: &BTreeMap<&str, &str>) -> pi_headless::config_check::ConfigDiagnostics {
        let path_env = PathEnv::from_map(BTreeMap::from([(
            "PI_CODING_AGENT_DIR",
            self.agent_dir.to_string_lossy().to_string(),
        )]));

        collect_config_diagnostics(ConfigDiagnosticsOptions {
            cwd: self.cwd.clone(),
            path_env: &path_env,
            auth_env: env,
        })
        .expect("diagnostics should load")
    }

    fn write_auth_file(&self, key: &str, base_url: Option<&str>) {
        let base_url = base_url
            .map(|base_url| format!(r#","baseUrl":"{base_url}""#))
            .unwrap_or_default();
        fs::write(
            self.agent_dir.join("auth.json"),
            format!(r#"{{"openai":{{"type":"api_key","key":"{key}"{base_url}}}}}"#),
        )
        .unwrap();
    }
}
