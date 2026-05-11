use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
    time::{SystemTime, UNIX_EPOCH},
};

// Manual live smoke command:
// OPENAI_API_KEY=... PI_OPENAI_SMOKE_MODEL=... cargo test -p pi-cli --test live_smoke -- --ignored --nocapture
#[tokio::test]
#[ignore = "requires OPENAI_API_KEY and PI_OPENAI_SMOKE_MODEL"]
async fn live_openai_text_mode_smoke() {
    let model = std::env::var("PI_OPENAI_SMOKE_MODEL").expect("PI_OPENAI_SMOKE_MODEL required");
    let api_key = std::env::var("OPENAI_API_KEY").expect("OPENAI_API_KEY required");
    assert!(!model.trim().is_empty());
    assert!(!api_key.trim().is_empty());

    let output = isolated_command()
        .args([
            "--provider",
            "openai",
            "--model",
            model.as_str(),
            "--print",
            "Say only: pong",
        ])
        .env("OPENAI_API_KEY", api_key)
        .output()
        .expect("pi should run");

    assert!(
        output.status.success(),
        "expected success, stderr: {}",
        stderr(&output)
    );

    let stdout = stdout(&output);
    assert!(
        stdout.to_ascii_lowercase().contains("pong") || !stdout.trim().is_empty(),
        "expected stdout to contain pong or non-empty text, got: {stdout:?}"
    );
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
            "pi-cli-live-smoke-{}-{}",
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

fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).expect("stdout should be UTF-8")
}

fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).expect("stderr should be UTF-8")
}
