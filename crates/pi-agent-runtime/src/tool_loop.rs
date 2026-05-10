use std::{collections::HashMap, path::Path};

use pi_agent_types::tool::{ToolCall, ToolResult};
use pi_tools::{Tool, ToolContext};
use serde_json::Value;

pub(crate) async fn execute_tool_call(
    tools: &HashMap<String, Box<dyn Tool>>,
    cwd: &Path,
    tool_call: &ToolCall,
) -> ToolResult {
    let Some(tool) = tools.get(&tool_call.name) else {
        return ToolResult {
            call_id: tool_call.id.clone(),
            name: tool_call.name.clone(),
            success: false,
            content: format!("unknown tool: {}", tool_call.name),
        };
    };

    let context = ToolContext::with_call_id(cwd, tool_call.id.clone());
    match tool
        .execute(&context, Value::Object(tool_call.arguments.clone()))
        .await
    {
        Ok(result) => result,
        Err(error) => ToolResult {
            call_id: tool_call.id.clone(),
            name: tool_call.name.clone(),
            success: false,
            content: error.to_string(),
        },
    }
}
