use std::io;
use std::process::{Output, Stdio};
use std::sync::Arc;

use pi_ai_types::tool::{ToolDefinition, ToolResult};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::{Child, Command};
use tokio::sync::{Mutex, mpsc};
use tokio::task::JoinHandle;
use tokio::time::{Duration, timeout};

use crate::fs_tools::tool_result;
use crate::{Tool, ToolContext, ToolError};

const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);
const DEFAULT_MAX_OUTPUT_BYTES: usize = 64 * 1024;
const TRUNCATION_MARKER: &str = "\n[truncated]";
const TIMEOUT_TERM_GRACE: Duration = Duration::from_millis(250);
const TIMEOUT_KILL_WAIT: Duration = Duration::from_millis(250);

#[derive(Debug, Clone)]
pub struct BashTool {
    timeout: Duration,
    max_output_bytes: usize,
}

impl BashTool {
    #[must_use]
    pub fn with_limits(timeout: Duration, max_output_bytes: usize) -> Self {
        Self {
            timeout,
            max_output_bytes,
        }
    }
}

impl Default for BashTool {
    fn default() -> Self {
        Self::with_limits(DEFAULT_TIMEOUT, DEFAULT_MAX_OUTPUT_BYTES)
    }
}

#[derive(Debug, Deserialize)]
struct BashArgs {
    command: String,
}

#[async_trait::async_trait]
impl Tool for BashTool {
    fn name(&self) -> &'static str {
        "bash"
    }

    fn definition(&self) -> ToolDefinition {
        ToolDefinition {
            name: self.name().to_owned(),
            description: "Run a bash command in the workspace".into(),
            schema: json!({
                "type": "object",
                "properties": {
                    "command": { "type": "string" }
                },
                "required": ["command"]
            }),
        }
    }

    async fn execute(
        &self,
        tool_context: &ToolContext,
        arguments: Value,
    ) -> Result<ToolResult, ToolError> {
        let args: BashArgs = serde_json::from_value(arguments)?;
        let run = self.run_command(tool_context, args.command).await?;
        let output = run.output;
        let status = output.status.code().unwrap_or(-1);
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        let command_output = format!(
            "status: {status}\nstdout:\n{}stderr:\n{}",
            ensure_trailing_newline(&stdout),
            ensure_trailing_newline(&stderr)
        );
        let command_output = truncate_output(&command_output, self.max_output_bytes);
        Ok(tool_result(
            tool_context,
            self.name(),
            output.status.success() && !run.output_truncated,
            command_output,
        ))
    }
}

struct CommandRun {
    output: Output,
    output_truncated: bool,
}

impl BashTool {
    async fn run_command(
        &self,
        tool_context: &ToolContext,
        command_text: String,
    ) -> Result<CommandRun, ToolError> {
        let mut command = Command::new("/bin/bash");
        command
            .arg("-lc")
            .arg(command_text)
            .current_dir(&tool_context.cwd)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        configure_timeout_cleanup(&mut command);

        let mut child = command.spawn()?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| io::Error::other("child stdout pipe was not available"))?;
        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| io::Error::other("child stderr pipe was not available"))?;

        let budget = Arc::new(Mutex::new(CaptureBudget::new(self.max_output_bytes)));
        let (cap_sender, mut cap_receiver) = mpsc::unbounded_channel();
        let stdout_task = tokio::spawn(read_bounded(
            stdout,
            Arc::clone(&budget),
            cap_sender.clone(),
        ));
        let stderr_task = tokio::spawn(read_bounded(stderr, budget, cap_sender));

        let (status, stopped_at_output_cap) = tokio::select! {
            wait_result = timeout(self.timeout, child.wait()) => {
                let Ok(status) = wait_result else {
                    terminate_timed_out_child(&mut child).await;
                    stdout_task.abort();
                    stderr_task.abort();
                    return Err(ToolError::CommandTimedOut {
                        timeout: self.timeout,
                    });
                };
                (status?, false)
            }
            Some(()) = cap_receiver.recv() => {
                let status = terminate_output_limited_child(&mut child).await?;
                (status, true)
            }
        };

        let stdout = await_capture_task(stdout_task).await?;
        let stderr = await_capture_task(stderr_task).await?;
        let output_truncated = stopped_at_output_cap || stdout.truncated || stderr.truncated;

        Ok(CommandRun {
            output: Output {
                status,
                stdout: stdout.bytes,
                stderr: stderr.bytes,
            },
            output_truncated,
        })
    }
}

struct CapturedStream {
    bytes: Vec<u8>,
    truncated: bool,
}

struct CaptureBudget {
    remaining: usize,
    exceeded: bool,
}

impl CaptureBudget {
    fn new(max_output_bytes: usize) -> Self {
        Self {
            remaining: max_output_bytes,
            exceeded: false,
        }
    }
}

async fn read_bounded<R>(
    mut reader: R,
    budget: Arc<Mutex<CaptureBudget>>,
    cap_sender: mpsc::UnboundedSender<()>,
) -> io::Result<CapturedStream>
where
    R: AsyncRead + Unpin,
{
    let mut bytes = Vec::new();
    let mut truncated = false;
    let mut chunk = [0_u8; 8 * 1024];

    loop {
        let read = reader.read(&mut chunk).await?;
        if read == 0 {
            break;
        }

        let mut budget = budget.lock().await;
        if budget.remaining == 0 {
            truncated = true;
            notify_output_cap(&mut budget, &cap_sender);
            break;
        }

        let captured = read.min(budget.remaining);
        bytes.extend_from_slice(&chunk[..captured]);
        budget.remaining -= captured;

        if captured < read {
            truncated = true;
            notify_output_cap(&mut budget, &cap_sender);
            break;
        }
    }

    Ok(CapturedStream { bytes, truncated })
}

fn notify_output_cap(budget: &mut CaptureBudget, cap_sender: &mpsc::UnboundedSender<()>) {
    if !budget.exceeded {
        budget.exceeded = true;
        let _ = cap_sender.send(());
    }
}

async fn await_capture_task(
    task: JoinHandle<io::Result<CapturedStream>>,
) -> io::Result<CapturedStream> {
    task.await
        .map_err(|error| io::Error::other(format!("output capture task failed: {error}")))?
}

#[cfg(unix)]
fn configure_timeout_cleanup(command: &mut Command) {
    command.process_group(0);
}

#[cfg(not(unix))]
fn configure_timeout_cleanup(_command: &mut Command) {}

async fn terminate_output_limited_child(child: &mut Child) -> io::Result<std::process::ExitStatus> {
    terminate_child(child)
        .await?
        .ok_or_else(|| io::Error::other("command did not exit after output cap termination"))
}

#[cfg(unix)]
async fn terminate_timed_out_child(child: &mut Child) {
    let _ = terminate_child(child).await;
}

#[cfg(not(unix))]
async fn terminate_timed_out_child(child: &mut Child) {
    let _ = terminate_child(child).await;
}

#[cfg(unix)]
async fn terminate_child(child: &mut Child) -> io::Result<Option<std::process::ExitStatus>> {
    let Some(pid) = child.id() else {
        child.kill().await?;
        return child.wait().await.map(Some);
    };

    let mut status = None;

    kill_process_group(pid, "TERM");
    if let Ok(term_status) = timeout(TIMEOUT_TERM_GRACE, child.wait()).await {
        status = term_status.ok();
    }

    kill_process_group(pid, "KILL");
    if status.is_none() {
        if let Ok(killed_status) = timeout(TIMEOUT_KILL_WAIT, child.wait()).await {
            status = killed_status.ok();
        }
    }

    Ok(status)
}

#[cfg(not(unix))]
async fn terminate_child(child: &mut Child) -> io::Result<Option<std::process::ExitStatus>> {
    child.kill().await?;
    child.wait().await.map(Some)
}

#[cfg(unix)]
fn kill_process_group(pid: u32, signal: &str) {
    let _ = std::process::Command::new("/bin/kill")
        .arg(format!("-{signal}"))
        .arg("--")
        .arg(format!("-{pid}"))
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

fn truncate_output(content: &str, max_output_bytes: usize) -> String {
    let effective_max_output_bytes = max_output_bytes.max(TRUNCATION_MARKER.len());
    if content.len() <= effective_max_output_bytes {
        return content.to_owned();
    }

    let prefix_len = previous_char_boundary(
        content,
        effective_max_output_bytes - TRUNCATION_MARKER.len(),
    );
    format!("{}{}", &content[..prefix_len], TRUNCATION_MARKER)
}

fn previous_char_boundary(content: &str, index: usize) -> usize {
    let mut boundary = index.min(content.len());
    while !content.is_char_boundary(boundary) {
        boundary -= 1;
    }
    boundary
}

fn ensure_trailing_newline(content: &str) -> String {
    if content.ends_with('\n') {
        content.to_owned()
    } else {
        format!("{content}\n")
    }
}
