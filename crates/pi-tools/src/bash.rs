use pi_agent_types::tool::{ToolDefinition, ToolResult};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::process::Command;

use crate::fs_tools::tool_result;
use crate::{Tool, ToolContext, ToolError};

#[derive(Debug, Default)]
pub struct BashTool;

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
        let output = Command::new("/bin/bash")
            .arg("-lc")
            .arg(args.command)
            .current_dir(&tool_context.cwd)
            .output()
            .await?;
        let status = output.status.code().unwrap_or(-1);
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        let command_output = format!(
            "status: {status}\nstdout:\n{}stderr:\n{}",
            ensure_trailing_newline(&stdout),
            ensure_trailing_newline(&stderr)
        );
        Ok(tool_result(
            tool_context,
            self.name(),
            output.status.success(),
            command_output,
        ))
    }
}

fn ensure_trailing_newline(content: &str) -> String {
    if content.ends_with('\n') {
        content.to_owned()
    } else {
        format!("{content}\n")
    }
}
