use std::{
    fs,
    io::Write,
    path::PathBuf,
    process::{Command, Output, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};

use serde_json::{Value, json};
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{method, path},
};

const CLI_API_KEY: &str = "sk-cli-secret";

#[test]
fn mock_openai_text_prints_assistant_text_to_stdout() {
    let output = pi(["--mock", "openai-text", "--print", "hello"]);

    assert!(
        output.status.success(),
        "expected success, stderr: {}",
        stderr(&output)
    );
    assert_eq!(stdout(&output), "hello");
    assert_eq!(stderr(&output), "");
}

#[test]
fn no_args_routes_to_interactive_test_hook() {
    let output = isolated_command()
        .env("PI_TUI_TEST_EXIT", "1")
        .output()
        .expect("pi should run");

    assert!(
        output.status.success(),
        "expected success, stderr: {}",
        stderr(&output)
    );
    assert_eq!(stdout(&output), "");
    assert!(stderr(&output).contains("Rust TUI test startup"));
}

#[test]
fn explicit_interactive_routes_to_interactive_test_hook() {
    let output = isolated_command()
        .arg("--interactive")
        .env("PI_TUI_TEST_EXIT", "1")
        .output()
        .expect("pi should run");

    assert!(
        output.status.success(),
        "expected success, stderr: {}",
        stderr(&output)
    );
    assert_eq!(stdout(&output), "");
    assert!(stderr(&output).contains("Rust TUI test startup"));
}

#[test]
fn mock_openai_text_print_mode_supports_no_session() {
    let output = pi([
        "--mock",
        "openai-text",
        "--print",
        "--no-session",
        "--no-context-files",
        "--no-tools",
        "hello",
    ]);

    assert!(
        output.status.success(),
        "expected success, stderr: {}",
        stderr(&output)
    );
    assert_eq!(stdout(&output), "hello");
    assert_eq!(stderr(&output), "");
}

#[test]
fn list_models_text_does_not_require_auth_or_prompt() {
    let output = pi(["--list-models"]);

    assert!(
        output.status.success(),
        "expected success, stderr: {}",
        stderr(&output)
    );
    assert!(stdout(&output).contains("gpt-5"));
    assert_eq!(stderr(&output), "");
}

#[test]
fn list_models_json_does_not_require_auth_or_prompt() {
    let output = pi(["--mode", "json", "--list-models"]);

    assert!(
        output.status.success(),
        "expected success, stderr: {}",
        stderr(&output)
    );
    assert_eq!(stderr(&output), "");

    let value: Value = serde_json::from_str(&stdout(&output)).expect("stdout should be JSON");
    assert_eq!(value["type"], "model_list");
    assert!(
        value["models"]
            .as_array()
            .is_some_and(|models| { models.iter().any(|model| model["modelId"] == "gpt-5") })
    );
}

#[test]
fn config_check_text_reports_missing_auth_without_prompt() {
    let output = pi(["--config-check"]);

    assert!(
        output.status.success(),
        "expected success, stderr: {}",
        stderr(&output)
    );
    assert_eq!(stderr(&output), "");
    assert!(stdout(&output).contains("OpenAI auth: missing"));
}

#[test]
fn config_check_json_reports_env_auth_without_leaking_secret() {
    let output = isolated_command()
        .args(["--mode", "json", "--config-check"])
        .env("OPENAI_API_KEY", CLI_API_KEY)
        .output()
        .expect("pi should run");

    assert!(
        output.status.success(),
        "expected success, stderr: {}",
        stderr(&output)
    );
    assert_eq!(stderr(&output), "");
    assert!(!stdout(&output).contains(CLI_API_KEY));

    let value: Value = serde_json::from_str(&stdout(&output)).expect("stdout should be JSON");
    assert_eq!(value["type"], "config_check");
    assert_eq!(value["openaiAuth"]["present"], true);
    assert_eq!(value["openaiAuth"]["selectedSource"], "environment");
}

#[test]
fn list_sessions_text_lists_rust_session() {
    let temp = tempfile::tempdir().expect("create temp dir");
    write_smoke_session(&temp.path().join("session-smoke.jsonl"), "session-smoke");

    let output = isolated_command()
        .arg("--session-dir")
        .arg(temp.path())
        .arg("--list-sessions")
        .output()
        .expect("pi should run");

    assert!(
        output.status.success(),
        "expected success, stderr: {}",
        stderr(&output)
    );
    assert_eq!(stderr(&output), "");
    assert!(stdout(&output).contains("session-smoke"));
}

#[test]
fn show_session_json_reports_metadata() {
    let temp = tempfile::tempdir().expect("create temp dir");
    write_smoke_session(&temp.path().join("session-smoke.jsonl"), "session-smoke");

    let output = isolated_command()
        .args(["--mode", "json", "--show-session", "session-smoke"])
        .arg("--session-dir")
        .arg(temp.path())
        .output()
        .expect("pi should run");

    assert!(
        output.status.success(),
        "expected success, stderr: {}",
        stderr(&output)
    );
    assert_eq!(stderr(&output), "");

    let value: Value = serde_json::from_str(&stdout(&output)).expect("stdout should be JSON");
    assert_eq!(value["type"], "session");
    assert_eq!(value["session"]["id"], "session-smoke");
}

#[test]
fn export_session_text_prints_active_branch() {
    let temp = tempfile::tempdir().expect("create temp dir");
    write_smoke_session(&temp.path().join("session-smoke.jsonl"), "session-smoke");

    let output = isolated_command()
        .args(["--export-session", "session-smoke"])
        .arg("--session-dir")
        .arg(temp.path())
        .output()
        .expect("pi should run");

    assert!(
        output.status.success(),
        "expected success, stderr: {}",
        stderr(&output)
    );
    assert_eq!(stderr(&output), "");
    assert!(stdout(&output).contains("# Session session-smoke"));
    assert!(stdout(&output).contains("## user\nhello"));
    assert!(stdout(&output).contains("## assistant\nworld"));
}

#[test]
fn export_session_json_mode_text_format_wraps_text_payload() {
    let temp = tempfile::tempdir().expect("create temp dir");
    write_smoke_session(&temp.path().join("session-smoke.jsonl"), "session-smoke");

    let output = isolated_command()
        .args(["--mode", "json", "--export-session", "session-smoke"])
        .arg("--session-dir")
        .arg(temp.path())
        .output()
        .expect("pi should run");

    assert!(
        output.status.success(),
        "expected success, stderr: {}",
        stderr(&output)
    );
    assert_eq!(stderr(&output), "");

    let value: Value = serde_json::from_str(&stdout(&output)).expect("stdout should be JSON");
    assert_eq!(value["type"], "session_export");
    assert_eq!(value["format"], "text");
    assert_eq!(value["session"]["id"], "session-smoke");
    assert!(
        value["content"]
            .as_str()
            .unwrap()
            .contains("## assistant\nworld")
    );
}

#[test]
fn mock_openai_text_json_mode_emits_session_event_and_result_envelopes() {
    let output = pi(["--mock", "openai-text", "--mode", "json", "hello"]);

    assert!(
        output.status.success(),
        "expected success, stderr: {}",
        stderr(&output)
    );
    assert_eq!(stderr(&output), "");

    let lines = stdout_json_lines(&output);
    assert_eq!(
        lines.first().and_then(|value| value["type"].as_str()),
        Some("session")
    );
    assert_eq!(
        lines.last().and_then(|value| value["type"].as_str()),
        Some("result")
    );
    assert_eq!(
        lines.last().and_then(|value| value["success"].as_bool()),
        Some(true)
    );
    assert!(lines.iter().any(|value| {
        value
            == &json!({
                "type": "event",
                "event": {
                    "type": "assistant_text",
                    "text": "hello"
                }
            })
    }));
    assert!(lines.iter().any(|value| {
        value
            == &json!({
                "type": "event",
                "event": {
                    "type": "stop",
                    "reason": "stop"
                }
            })
    }));

    let session_path = PathBuf::from(
        lines[0]["path"]
            .as_str()
            .expect("session path should be present"),
    );
    let session_entries = session_json_lines(&session_path);
    assert!(session_entries.iter().any(|entry| {
        entry["type"] == "message"
            && entry["message"]["role"] == "user"
            && entry["message"]["content"] == "hello"
    }));
    assert!(session_entries.iter().any(|entry| {
        entry["type"] == "message"
            && entry["message"]["role"] == "assistant"
            && entry["message"]["content"]
                .as_array()
                .is_some_and(|content| {
                    content
                        .iter()
                        .any(|part| part["type"] == "text" && part["text"] == "hello")
                })
    }));
}

#[test]
fn mock_openai_text_rpc_mode_handles_prompt_get_state_and_shutdown() {
    let output = pi_with_stdin(
        ["--mock", "openai-text", "--mode", "rpc"],
        concat!(
            "{\"type\":\"prompt\",\"id\":\"prompt-1\",\"message\":\"hello\"}\n",
            "{\"type\":\"get_state\",\"id\":\"state-1\"}\n",
            "{\"type\":\"shutdown\",\"id\":\"shutdown-1\"}\n",
        ),
    );

    assert!(
        output.status.success(),
        "expected success, stderr: {}",
        stderr(&output)
    );
    assert_eq!(stderr(&output), "");

    let lines = stdout_json_lines(&output);
    assert_eq!(
        lines.first(),
        Some(&json!({"type": "ready", "protocol": "pi-rpc-v0"}))
    );
    assert!(lines.iter().any(|value| {
        value
            == &json!({
                "type": "event",
                "id": "prompt-1",
                "event": {
                    "type": "assistant_text",
                    "text": "hello"
                }
            })
    }));
    assert!(lines.iter().any(|value| {
        value["type"] == "response"
            && value["id"] == "prompt-1"
            && value["success"] == true
            && value["result"]["type"] == "prompt"
            && value["result"]["sessionId"].as_str().is_some()
    }));
    assert!(lines.iter().any(|value| {
        value["type"] == "response"
            && value["id"] == "state-1"
            && value["success"] == true
            && value["result"]["type"] == "state"
            && value["result"]["state"]["model"]["provider"] == "openai-text"
            && value["result"]["state"]["model"]["id"] == "openai-text"
    }));
    let state = lines
        .iter()
        .find(|value| value["type"] == "response" && value["id"] == "state-1")
        .expect("state response should be present");
    assert_eq!(state["result"]["state"]["protocolVersion"], "pi-rpc-v0");
    assert!(state["result"]["state"]["sessionPath"].as_str().is_some());
    assert!(state["result"]["state"]["cwd"].as_str().is_some());
    assert_eq!(state["result"]["state"]["providerId"], "openai-text");
    assert_eq!(state["result"]["state"]["modelId"], "openai-text");
    assert!(state["result"]["state"]["toolNames"].as_array().is_some());
    assert_eq!(state["result"]["state"]["activePrompt"], false);
    assert!(lines.iter().any(|value| {
        value
            == &json!({
                "type": "response",
                "id": "shutdown-1",
                "success": true,
                "result": {
                    "type": "shutdown"
                }
            })
    }));
}

#[test]
fn mock_openai_text_rpc_idle_abort_does_not_poison_next_prompt() {
    let output = pi_with_stdin(
        ["--mock", "openai-text", "--mode", "rpc"],
        concat!(
            "{\"type\":\"abort\",\"id\":\"abort-1\"}\n",
            "{\"type\":\"prompt\",\"id\":\"prompt-1\",\"message\":\"hello\"}\n",
            "{\"type\":\"shutdown\",\"id\":\"shutdown-1\"}\n",
        ),
    );

    assert!(
        output.status.success(),
        "expected success, stderr: {}",
        stderr(&output)
    );
    assert_eq!(stderr(&output), "");

    let lines = stdout_json_lines(&output);
    assert!(lines.iter().any(|value| {
        value
            == &json!({
                "type": "response",
                "id": "abort-1",
                "success": true,
                "result": {
                    "type": "abort"
                }
            })
    }));
    assert!(lines.iter().any(|value| {
        value
            == &json!({
                "type": "event",
                "id": "prompt-1",
                "event": {
                    "type": "assistant_text",
                    "text": "hello"
                }
            })
    }));
    assert!(lines.iter().any(|value| {
        value["type"] == "response"
            && value["id"] == "prompt-1"
            && value["success"] == true
            && value["result"]["type"] == "prompt"
    }));
}

#[test]
fn mock_mode_rejects_model_argument() {
    let output = pi(["--mock", "openai-text", "--model", "gpt-5", "hello"]);

    assert!(!output.status.success());
    assert_eq!(stdout(&output), "");
    assert!(
        stderr(&output).contains("--mock") && stderr(&output).contains("--model"),
        "expected stderr to mention conflicting mock/model args, got: {}",
        stderr(&output)
    );
}

#[test]
fn json_validation_failure_writes_error_and_terminal_result_to_stdout() {
    let output = pi([
        "--mock",
        "openai-text",
        "--mode",
        "json",
        "--model",
        "gpt-5",
        "hello",
    ]);

    assert!(!output.status.success());
    assert_eq!(stderr(&output), "");

    let lines = stdout_json_lines(&output);
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0]["type"], "error");
    assert_eq!(lines[0]["code"], "validation");
    assert!(
        lines[0]["message"]
            .as_str()
            .is_some_and(|message| { message.contains("--mock") && message.contains("--model") }),
        "expected validation message to mention --mock and --model, got: {lines:?}"
    );
    assert_eq!(
        lines[1],
        json!({
            "type": "result",
            "success": false
        })
    );
}

#[test]
fn json_print_mode_conflict_writes_json_failure_to_stdout() {
    let output = pi([
        "--mode",
        "json",
        "--print",
        "--mock",
        "openai-text",
        "hello",
    ]);

    assert!(!output.status.success());
    assert_eq!(stderr(&output), "");

    let lines = stdout_json_lines(&output);
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0]["type"], "error");
    assert_eq!(lines[0]["code"], "validation");
    assert!(
        lines[0]["message"]
            .as_str()
            .is_some_and(|message| { message.contains("--print") && message.contains("mode") }),
        "expected validation message to mention --print and mode, got: {lines:?}"
    );
    assert_eq!(
        lines[1],
        json!({
            "type": "result",
            "success": false
        })
    );
}

#[test]
fn json_live_provider_auth_failure_writes_terminal_result_after_error() {
    let output = pi([
        "--mode",
        "json",
        "--provider",
        "openai",
        "--model",
        "gpt-5",
        "hello",
    ]);

    assert!(!output.status.success());
    assert_eq!(stderr(&output), "");

    let lines = stdout_json_lines(&output);
    assert_eq!(
        lines.first().and_then(|value| value["type"].as_str()),
        Some("session")
    );
    assert!(
        lines.iter().any(|value| {
            value["type"] == "error"
                && value["code"] == "missing_auth"
                && value["message"]
                    .as_str()
                    .is_some_and(|message| message.contains("OPENAI_API_KEY"))
        }),
        "expected missing auth error, got: {lines:?}"
    );
    assert_eq!(
        lines.last(),
        Some(&json!({
            "type": "result",
            "success": false,
            "sessionId": lines[0]["id"].as_str().expect("session id should be present"),
        }))
    );
}

#[test]
fn explicit_openai_provider_uses_smoke_model_env_before_auth_resolution() {
    let output = isolated_command()
        .args(["--mode", "json", "--provider", "openai", "hello"])
        .env("PI_OPENAI_SMOKE_MODEL", "gpt-5-nano")
        .output()
        .expect("pi should run");

    assert!(!output.status.success());
    assert_eq!(stderr(&output), "");

    let lines = stdout_json_lines(&output);
    assert_eq!(
        lines.first().and_then(|value| value["type"].as_str()),
        Some("session")
    );
    assert!(
        lines.iter().any(|value| {
            value["type"] == "error"
                && value["code"] == "missing_auth"
                && value["message"]
                    .as_str()
                    .is_some_and(|message| message.contains("OPENAI_API_KEY"))
        }),
        "expected missing auth after env model resolution, got: {lines:?}"
    );
}

#[tokio::test]
async fn live_provider_error_redacts_secret_from_stderr() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/responses"))
        .respond_with(
            ResponseTemplate::new(401)
                .insert_header("content-type", "application/json")
                .set_body_string(concat!(
                    "{\"error\":{\"message\":\"authorization: Bearer sk-cli-secret\",",
                    "\"type\":\"invalid_request_error\",\"code\":\"secret_echo\"}}",
                )),
        )
        .expect(1)
        .mount(&server)
        .await;

    let output = isolated_command()
        .args(["--provider", "openai", "--model", "gpt-5", "hello"])
        .env("OPENAI_API_KEY", CLI_API_KEY)
        .env("OPENAI_BASE_URL", format!("{}/v1", server.uri()))
        .env("NO_PROXY", "*")
        .env_remove("HTTP_PROXY")
        .env_remove("HTTPS_PROXY")
        .env_remove("ALL_PROXY")
        .env_remove("http_proxy")
        .env_remove("https_proxy")
        .env_remove("all_proxy")
        .output()
        .expect("pi should run");

    assert!(!output.status.success());
    assert_eq!(stdout(&output), "");
    assert!(stderr(&output).contains("[REDACTED]"));
    assert!(!stderr(&output).contains(CLI_API_KEY));
}

#[test]
fn prompt_without_provider_model_or_mock_fails_clearly() {
    let output = pi(["hello"]);

    assert!(!output.status.success());
    assert_eq!(stdout(&output), "");
    assert!(
        stderr(&output).contains("provider") || stderr(&output).contains("--mock"),
        "expected stderr to explain provider selection, got: {}",
        stderr(&output)
    );
}

#[test]
fn mock_mode_ignores_openai_base_url_and_proxy_env() {
    let output = isolated_command()
        .args(["--mock", "openai-text", "--print", "hello"])
        .env("OPENAI_BASE_URL", "not a url")
        .env("HTTP_PROXY", "http://127.0.0.1:9")
        .env("HTTPS_PROXY", "http://127.0.0.1:9")
        .env("ALL_PROXY", "http://127.0.0.1:9")
        .env("http_proxy", "http://127.0.0.1:9")
        .env("https_proxy", "http://127.0.0.1:9")
        .env("all_proxy", "http://127.0.0.1:9")
        .output()
        .expect("pi should run");

    assert!(
        output.status.success(),
        "expected success, stderr: {}",
        stderr(&output)
    );
    assert_eq!(stdout(&output), "hello");
    assert_eq!(stderr(&output), "");
}

fn pi<const N: usize>(args: [&str; N]) -> Output {
    isolated_command()
        .args(args)
        .output()
        .expect("pi should run")
}

fn pi_with_stdin<const N: usize>(args: [&str; N], input: &str) -> Output {
    let mut child = isolated_command()
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("pi should spawn");

    child
        .stdin
        .as_mut()
        .expect("stdin should be piped")
        .write_all(input.as_bytes())
        .expect("stdin should be written");

    child.wait_with_output().expect("pi should run")
}

fn isolated_command() -> Command {
    let paths = IsolatedPaths::create();
    let mut command = Command::new(env!("CARGO_BIN_EXE_pi"));
    command
        .env("PI_CODING_AGENT_DIR", paths.agent_dir)
        .env("PI_CODING_AGENT_SESSION_DIR", paths.session_dir)
        .env_remove("OPENAI_API_KEY")
        .env_remove("OPENAI_BASE_URL")
        .env_remove("PI_OPENAI_SMOKE_MODEL")
        .env_remove("HTTP_PROXY")
        .env_remove("HTTPS_PROXY")
        .env_remove("ALL_PROXY")
        .env_remove("http_proxy")
        .env_remove("https_proxy")
        .env_remove("all_proxy");
    command
}

struct IsolatedPaths {
    agent_dir: PathBuf,
    session_dir: PathBuf,
}

impl IsolatedPaths {
    fn create() -> Self {
        let base = std::env::temp_dir().join(format!(
            "pi-cli-smoke-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("time should be after epoch")
                .as_nanos()
        ));
        let agent_dir = base.join("agent");
        let session_dir = base.join("sessions");
        fs::create_dir_all(&agent_dir).expect("agent dir should be created");
        fs::create_dir_all(&session_dir).expect("session dir should be created");

        Self {
            agent_dir,
            session_dir,
        }
    }
}

fn stdout_json_lines(output: &Output) -> Vec<Value> {
    stdout(output)
        .lines()
        .map(|line| serde_json::from_str(line).expect("stdout line should be JSON"))
        .collect()
}

fn session_json_lines(path: &PathBuf) -> Vec<Value> {
    fs::read_to_string(path)
        .expect("session should be readable")
        .lines()
        .map(|line| serde_json::from_str(line).expect("session line should be JSON"))
        .collect()
}

fn write_smoke_session(path: &std::path::Path, id: &str) {
    let header = json!({
        "type": "session",
        "version": 2,
        "id": id,
        "timestamp": "2026-05-10T00:00:00.000Z",
        "cwd": "/tmp/pi-project"
    });
    let user = json!({
        "type": "message",
        "id": "root",
        "parentId": null,
        "timestamp": "2026-05-10T00:00:01.000Z",
        "message": {
            "role": "user",
            "content": "hello",
            "timestamp": 123
        }
    });
    let assistant = json!({
        "type": "message",
        "id": "active-leaf",
        "parentId": "root",
        "timestamp": "2026-05-10T00:00:02.000Z",
        "message": {
            "role": "assistant",
            "content": [{"type": "text", "text": "world"}],
            "api": "fake",
            "provider": "fake",
            "model": "fake-model",
            "diagnostics": [],
            "usage": {
                "input": 1,
                "output": 1,
                "cacheRead": 0,
                "cacheWrite": 0,
                "totalTokens": 2,
                "cost": {
                    "input": 0.0,
                    "output": 0.0,
                    "cacheRead": 0.0,
                    "cacheWrite": 0.0,
                    "total": 0.0
                }
            },
            "stopReason": "stop",
            "timestamp": 124
        }
    });
    fs::write(
        path,
        format!(
            "{}\n{}\n{}\n",
            serde_json::to_string(&header).unwrap(),
            serde_json::to_string(&user).unwrap(),
            serde_json::to_string(&assistant).unwrap()
        ),
    )
    .expect("write smoke session");
}

fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).expect("stdout should be UTF-8")
}

fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).expect("stderr should be UTF-8")
}
