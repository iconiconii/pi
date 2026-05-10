use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use pi_tools::{BashTool, Tool, ToolContext};
use serde_json::json;

fn temp_workspace(name: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock should be after epoch")
        .as_nanos();
    let path = std::env::temp_dir().join(format!("pi-tools-{name}-{nanos}"));
    std::fs::create_dir_all(&path).expect("temp workspace should be created");
    path
}

fn context(cwd: &Path) -> ToolContext {
    ToolContext::new(cwd)
}

#[tokio::test]
async fn bash_executes_in_context_cwd_and_captures_stdout_stderr_and_status() {
    let cwd = temp_workspace("bash-cwd");
    std::fs::write(cwd.join("marker.txt"), "present").expect("marker should be written");

    let result = BashTool
        .execute(
            &context(&cwd),
            json!({
                "command": "pwd; cat marker.txt; echo err-line >&2"
            }),
        )
        .await
        .expect("bash command should run");

    assert_eq!("bash", result.name);
    assert!(result.success);
    assert_eq!(
        format!(
            "status: 0\nstdout:\n{}\npresent\nstderr:\nerr-line\n",
            cwd.display()
        ),
        result.content
    );
}

#[tokio::test]
async fn bash_non_zero_exit_returns_failed_tool_result() {
    let cwd = temp_workspace("bash-non-zero");

    let result = BashTool
        .execute(
            &context(&cwd),
            json!({
                "command": "echo before; echo nope >&2; exit 7"
            }),
        )
        .await
        .expect("non-zero exit should still return a tool result");

    assert_eq!("bash", result.name);
    assert!(!result.success);
    assert_eq!(
        "status: 7\nstdout:\nbefore\nstderr:\nnope\n",
        result.content
    );
}

#[tokio::test]
async fn bash_result_uses_context_call_id_when_present() {
    let cwd = temp_workspace("bash-call-id");

    let result = BashTool
        .execute(
            &ToolContext::with_call_id(&cwd, "call-bash-1"),
            json!({
                "command": "echo ok"
            }),
        )
        .await
        .expect("bash command should run");

    assert_eq!("call-bash-1", result.call_id);
}
