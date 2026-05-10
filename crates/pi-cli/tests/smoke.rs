use std::process::{Command, Output};

use serde_json::{Value, json};
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{method, path},
};

const CLI_API_KEY: &str = "sk-cli-secret";

#[test]
fn mock_openai_text_writes_runtime_events_as_jsonl() {
    let output = pi_cli(["smoke", "--mock", "openai-text", "--prompt", "hello"]);

    assert!(
        output.status.success(),
        "expected success, stderr: {}",
        stderr(&output)
    );
    assert_eq!(stderr(&output), "");

    let events = stdout_json_lines(&output);
    assert_eq!(
        events,
        vec![
            json!({
                "type": "assistant_text",
                "text": "hello"
            }),
            json!({
                "type": "stop",
                "reason": "stop"
            }),
        ]
    );
}

#[test]
fn invalid_mock_name_exits_nonzero_and_writes_error_to_stderr() {
    let output = pi_cli(["smoke", "--mock", "bogus", "--prompt", "hello"]);

    assert!(!output.status.success());
    assert_eq!(stdout(&output), "");
    assert!(
        stderr(&output).contains("bogus"),
        "expected stderr to mention invalid mock, got: {}",
        stderr(&output)
    );
}

#[test]
fn mock_mode_rejects_model_argument() {
    let output = pi_cli([
        "smoke",
        "--mock",
        "openai-text",
        "--model",
        "gpt-5",
        "--prompt",
        "hello",
    ]);

    assert!(!output.status.success());
    assert_eq!(stdout(&output), "");
    assert!(
        stderr(&output).contains("--model"),
        "expected stderr to mention conflicting model argument, got: {}",
        stderr(&output)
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

    let output = Command::new(env!("CARGO_BIN_EXE_pi-cli"))
        .args([
            "smoke",
            "--provider",
            "openai",
            "--model",
            "gpt-5",
            "--prompt",
            "hello",
        ])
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
        .expect("pi-cli should run");

    assert!(!output.status.success());
    assert_eq!(stdout(&output), "");
    assert!(stderr(&output).contains("[REDACTED]"));
    assert!(!stderr(&output).contains(CLI_API_KEY));
}

fn pi_cli<const N: usize>(args: [&str; N]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_pi-cli"))
        .args(args)
        .output()
        .expect("pi-cli should run")
}

fn stdout_json_lines(output: &Output) -> Vec<Value> {
    stdout(output)
        .lines()
        .map(|line| serde_json::from_str(line).expect("stdout line should be JSON"))
        .collect()
}

fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).expect("stdout should be UTF-8")
}

fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).expect("stderr should be UTF-8")
}
