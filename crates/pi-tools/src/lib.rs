#![forbid(unsafe_code)]

use std::path::{Path, PathBuf};

use pi_ai_types::tool::{ToolDefinition, ToolResult};

pub mod bash;
pub mod error;
pub mod fs_tools;
pub mod mutation_queue;

pub use bash::BashTool;
pub use error::ToolError;
pub use fs_tools::{EditTool, FindTool, GrepTool, LsTool, ReadTool, WriteTool};
pub use mutation_queue::FileMutationQueue;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolContext {
    pub cwd: PathBuf,
    pub tool_call_id: Option<String>,
}

impl ToolContext {
    #[must_use]
    pub fn new(cwd: impl AsRef<Path>) -> Self {
        Self {
            cwd: cwd.as_ref().to_path_buf(),
            tool_call_id: None,
        }
    }

    #[must_use]
    pub fn with_call_id(cwd: impl AsRef<Path>, call_id: impl Into<String>) -> Self {
        Self {
            cwd: cwd.as_ref().to_path_buf(),
            tool_call_id: Some(call_id.into()),
        }
    }
}

#[async_trait::async_trait]
pub trait Tool: Send + Sync {
    fn name(&self) -> &'static str;

    fn definition(&self) -> ToolDefinition;

    async fn execute(
        &self,
        context: &ToolContext,
        arguments: serde_json::Value,
    ) -> Result<ToolResult, ToolError>;
}

#[must_use]
pub fn builtin_tools() -> Vec<Box<dyn Tool>> {
    vec![
        Box::new(ReadTool),
        Box::new(WriteTool),
        Box::new(EditTool),
        Box::new(LsTool),
        Box::new(FindTool),
        Box::new(GrepTool),
        Box::new(BashTool::default()),
    ]
}
