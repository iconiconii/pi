use std::path::Path;
use std::time::Duration;

use pi_tools::{BashTool, Tool, ToolContext, ToolError};
use serde_json::json;
use tempfile::TempDir;

fn temp_workspace() -> TempDir {
    tempfile::tempdir().expect("temp workspace should be created")
}

fn context(cwd: &Path) -> ToolContext {
    ToolContext::new(cwd)
}

#[tokio::test]
async fn bash_executes_in_context_cwd_and_captures_stdout_stderr_and_status() {
    let workspace = temp_workspace();
    let cwd = workspace.path();
    std::fs::write(cwd.join("marker.txt"), "present").expect("marker should be written");

    let result = BashTool::default()
        .execute(
            &context(cwd),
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
    let workspace = temp_workspace();
    let cwd = workspace.path();

    let result = BashTool::default()
        .execute(
            &context(cwd),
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
    let workspace = temp_workspace();
    let cwd = workspace.path();

    let result = BashTool::default()
        .execute(
            &ToolContext::with_call_id(cwd, "call-bash-1"),
            json!({
                "command": "echo ok"
            }),
        )
        .await
        .expect("bash command should run");

    assert_eq!("call-bash-1", result.call_id);
}

#[tokio::test]
async fn bash_timeout_returns_typed_error() {
    let workspace = temp_workspace();
    let cwd = workspace.path();
    let error = BashTool::with_limits(Duration::from_millis(50), 1024)
        .execute(
            &context(cwd),
            json!({
                "command": "sleep 5"
            }),
        )
        .await
        .expect_err("timeout should return an error");

    assert!(matches!(error, ToolError::CommandTimedOut { .. }));
}

#[tokio::test]
async fn bash_output_is_truncated_at_configured_byte_cap() {
    let workspace = temp_workspace();
    let cwd = workspace.path();
    let result = BashTool::with_limits(Duration::from_secs(2), 40)
        .execute(
            &context(cwd),
            json!({
                "command": "printf 'abcdefghijklmnopqrstuvwxyz'; printf '0123456789'"
            }),
        )
        .await
        .expect("command should run");

    assert!(result.success);
    assert!(
        result.content.len() <= 40,
        "content should not exceed configured byte cap: {:?}",
        result.content
    );
    assert!(
        result.content.contains("truncated"),
        "truncated output should be explicit: {:?}",
        result.content
    );
}

#[tokio::test]
async fn bash_unbounded_output_stops_at_configured_byte_cap() {
    let workspace = temp_workspace();
    let result = tokio::time::timeout(
        Duration::from_secs(1),
        BashTool::with_limits(Duration::from_secs(5), 80).execute(
            &context(workspace.path()),
            json!({
                "command": "while true; do printf 'xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx'; done"
            }),
        ),
    )
    .await
    .expect("output cap should stop command before the tool timeout")
    .expect("output-cap termination should return a tool result");

    assert!(
        !result.success,
        "output-cap termination should mark the command unsuccessful"
    );
    assert!(
        result.content.len() <= 80,
        "content should not exceed configured byte cap: {:?}",
        result.content
    );
    assert!(
        result.content.contains("truncated"),
        "truncated output should be explicit: {:?}",
        result.content
    );
}

#[tokio::test]
async fn bash_tiny_output_cap_still_returns_intelligible_truncation_marker() {
    let workspace = temp_workspace();
    let result = BashTool::with_limits(Duration::from_secs(2), 0)
        .execute(
            &context(workspace.path()),
            json!({
                "command": "printf 'abcdefghijklmnopqrstuvwxyz'"
            }),
        )
        .await
        .expect("command should run");

    assert!(
        !result.success,
        "output-cap termination should mark the command unsuccessful"
    );
    assert!(
        result.content.contains("truncated"),
        "tiny cap should preserve marker: {:?}",
        result.content
    );
}

#[cfg(unix)]
#[tokio::test]
async fn bash_timeout_kills_background_child_process_group() {
    let workspace = temp_workspace();
    let survived_path = workspace.path().join("survived.txt");

    let error = BashTool::with_limits(Duration::from_millis(100), 1024)
        .execute(
            &context(workspace.path()),
            json!({
                "command": "(sleep 1; echo survived > survived.txt) & wait"
            }),
        )
        .await
        .expect_err("timeout should return an error");

    assert!(matches!(error, ToolError::CommandTimedOut { .. }));

    tokio::time::sleep(Duration::from_millis(1_300)).await;
    assert!(
        !survived_path.exists(),
        "background child should not survive timeout cleanup"
    );
}

#[cfg(unix)]
#[tokio::test]
async fn bash_timeout_kills_term_ignoring_background_child() {
    let workspace = temp_workspace();
    let survived_path = workspace.path().join("term-ignored-survived.txt");

    let error = BashTool::with_limits(Duration::from_millis(100), 1024)
        .execute(
            &context(workspace.path()),
            json!({
                "command": "(trap '' TERM; sleep 1; echo survived > term-ignored-survived.txt) & wait"
            }),
        )
        .await
        .expect_err("timeout should return an error");

    assert!(matches!(error, ToolError::CommandTimedOut { .. }));

    tokio::time::sleep(Duration::from_millis(1_300)).await;
    assert!(
        !survived_path.exists(),
        "TERM-ignoring background child should not survive timeout cleanup"
    );
}
