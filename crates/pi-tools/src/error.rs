use std::path::PathBuf;
use std::time::Duration;

#[derive(Debug, thiserror::Error)]
pub enum ToolError {
    #[error("invalid arguments: {0}")]
    InvalidArguments(#[from] serde_json::Error),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("regex error: {0}")]
    Regex(#[from] regex::Error),
    #[error("walkdir error: {0}")]
    Walkdir(#[from] walkdir::Error),
    #[error("command timed out after {timeout:?}")]
    CommandTimedOut { timeout: Duration },
    #[error("path escapes tool cwd: {0}")]
    PathEscapesCwd(PathBuf),
    #[error("find text was not present in {path}")]
    FindTextAbsent { path: PathBuf },
}
