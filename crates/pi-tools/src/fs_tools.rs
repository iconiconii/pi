use std::cmp::Ordering;
use std::ffi::OsStr;
use std::fs;
use std::path::{Component, Path, PathBuf};

use pi_agent_types::tool::{ToolDefinition, ToolResult};
use regex::Regex;
use serde::Deserialize;
use serde_json::{Value, json};
use walkdir::WalkDir;

use crate::{Tool, ToolContext, ToolError};

#[derive(Debug, Default)]
pub struct ReadTool;

#[derive(Debug, Default)]
pub struct WriteTool;

#[derive(Debug, Default)]
pub struct EditTool;

#[derive(Debug, Default)]
pub struct LsTool;

#[derive(Debug, Default)]
pub struct FindTool;

#[derive(Debug, Default)]
pub struct GrepTool;

#[derive(Debug, Deserialize)]
struct PathArgs {
    path: String,
}

#[derive(Debug, Deserialize)]
struct WriteArgs {
    path: String,
    content: String,
}

#[derive(Debug, Deserialize)]
struct EditArgs {
    path: String,
    find: String,
    replace: String,
}

#[derive(Debug, Deserialize)]
struct OptionalPathArgs {
    path: Option<String>,
}

#[derive(Debug, Deserialize)]
struct FindArgs {
    path: Option<String>,
    pattern: String,
}

#[derive(Debug, Deserialize)]
struct GrepArgs {
    path: Option<String>,
    pattern: String,
}

#[async_trait::async_trait]
impl Tool for ReadTool {
    fn name(&self) -> &'static str {
        "read"
    }

    fn definition(&self) -> ToolDefinition {
        path_definition(self.name(), "Read a UTF-8 text file under the workspace")
    }

    async fn execute(
        &self,
        tool_context: &ToolContext,
        arguments: Value,
    ) -> Result<ToolResult, ToolError> {
        let args: PathArgs = serde_json::from_value(arguments)?;
        let path = resolve_existing_path(tool_context, &args.path)?;
        let file_content = fs::read_to_string(path)?;
        Ok(tool_result(tool_context, self.name(), true, file_content))
    }
}

#[async_trait::async_trait]
impl Tool for WriteTool {
    fn name(&self) -> &'static str {
        "write"
    }

    fn definition(&self) -> ToolDefinition {
        ToolDefinition {
            name: self.name().to_owned(),
            description: "Write a UTF-8 text file under the workspace".into(),
            schema: json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "content": { "type": "string" }
                },
                "required": ["path", "content"]
            }),
        }
    }

    async fn execute(
        &self,
        tool_context: &ToolContext,
        arguments: Value,
    ) -> Result<ToolResult, ToolError> {
        let args: WriteArgs = serde_json::from_value(arguments)?;
        let path = resolve_write_path(tool_context, &args.path)?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, args.content)?;
        Ok(tool_result(tool_context, self.name(), true, "written"))
    }
}

#[async_trait::async_trait]
impl Tool for EditTool {
    fn name(&self) -> &'static str {
        "edit"
    }

    fn definition(&self) -> ToolDefinition {
        ToolDefinition {
            name: self.name().to_owned(),
            description: "Replace matching UTF-8 text in a file under the workspace".into(),
            schema: json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "find": { "type": "string" },
                    "replace": { "type": "string" }
                },
                "required": ["path", "find", "replace"]
            }),
        }
    }

    async fn execute(
        &self,
        tool_context: &ToolContext,
        arguments: Value,
    ) -> Result<ToolResult, ToolError> {
        let args: EditArgs = serde_json::from_value(arguments)?;
        let path = resolve_existing_path(tool_context, &args.path)?;
        let file_content = fs::read_to_string(&path)?;
        if !file_content.contains(&args.find) {
            return Err(ToolError::FindTextAbsent { path });
        }
        let updated = file_content.replace(&args.find, &args.replace);
        fs::write(path, updated)?;
        Ok(tool_result(tool_context, self.name(), true, "edited"))
    }
}

#[async_trait::async_trait]
impl Tool for LsTool {
    fn name(&self) -> &'static str {
        "ls"
    }

    fn definition(&self) -> ToolDefinition {
        ToolDefinition {
            name: self.name().to_owned(),
            description: "List files and directories under the workspace".into(),
            schema: json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string" }
                }
            }),
        }
    }

    async fn execute(
        &self,
        tool_context: &ToolContext,
        arguments: Value,
    ) -> Result<ToolResult, ToolError> {
        let args: OptionalPathArgs = serde_json::from_value(arguments)?;
        let path = resolve_existing_path(tool_context, args.path.as_deref().unwrap_or("."))?;
        let mut entries = Vec::new();
        for entry in fs::read_dir(path)? {
            let entry = entry?;
            let file_name = entry.file_name().to_string_lossy().into_owned();
            let display = if entry.file_type()?.is_dir() {
                format!("{file_name}/")
            } else {
                file_name
            };
            entries.push(display);
        }
        entries.sort();
        Ok(tool_result(
            tool_context,
            self.name(),
            true,
            entries.join("\n"),
        ))
    }
}

#[async_trait::async_trait]
impl Tool for FindTool {
    fn name(&self) -> &'static str {
        "find"
    }

    fn definition(&self) -> ToolDefinition {
        pattern_definition(
            self.name(),
            "Find files under the workspace by filename pattern",
        )
    }

    async fn execute(
        &self,
        tool_context: &ToolContext,
        arguments: Value,
    ) -> Result<ToolResult, ToolError> {
        let args: FindArgs = serde_json::from_value(arguments)?;
        let root = resolve_existing_path(tool_context, args.path.as_deref().unwrap_or("."))?;
        let cwd = canonical_cwd(tool_context)?;
        let mut matches = Vec::new();

        for entry in sorted_walk(root)? {
            if !entry.file_type().is_file() {
                continue;
            }
            let file_name = entry.file_name();
            if wildcard_matches(file_name, &args.pattern) {
                matches.push(relative_display(&cwd, entry.path()));
            }
        }

        matches.sort();
        Ok(tool_result(
            tool_context,
            self.name(),
            true,
            matches.join("\n"),
        ))
    }
}

#[async_trait::async_trait]
impl Tool for GrepTool {
    fn name(&self) -> &'static str {
        "grep"
    }

    fn definition(&self) -> ToolDefinition {
        pattern_definition(
            self.name(),
            "Search UTF-8 files under the workspace by regex",
        )
    }

    async fn execute(
        &self,
        tool_context: &ToolContext,
        arguments: Value,
    ) -> Result<ToolResult, ToolError> {
        let args: GrepArgs = serde_json::from_value(arguments)?;
        let root = resolve_existing_path(tool_context, args.path.as_deref().unwrap_or("."))?;
        let cwd = canonical_cwd(tool_context)?;
        let pattern = Regex::new(&args.pattern)?;
        let mut snippets = Vec::new();

        for entry in sorted_walk(root)? {
            if !entry.file_type().is_file() {
                continue;
            }
            let file_content = fs::read_to_string(entry.path())?;
            for (index, line) in file_content.lines().enumerate() {
                if pattern.is_match(line) {
                    snippets.push(format!(
                        "{}:{}:{}",
                        relative_display(&cwd, entry.path()),
                        index + 1,
                        line
                    ));
                }
            }
        }

        Ok(tool_result(
            tool_context,
            self.name(),
            true,
            snippets.join("\n"),
        ))
    }
}

pub(crate) fn tool_result(
    context: &ToolContext,
    name: &str,
    success: bool,
    result_content: impl Into<String>,
) -> ToolResult {
    ToolResult {
        call_id: context.tool_call_id.clone().unwrap_or_default(),
        name: name.to_owned(),
        success,
        content: result_content.into(),
    }
}

fn path_definition(name: &str, description: &str) -> ToolDefinition {
    ToolDefinition {
        name: name.to_owned(),
        description: description.to_owned(),
        schema: json!({
            "type": "object",
            "properties": {
                "path": { "type": "string" }
            },
            "required": ["path"]
        }),
    }
}

fn pattern_definition(name: &str, description: &str) -> ToolDefinition {
    ToolDefinition {
        name: name.to_owned(),
        description: description.to_owned(),
        schema: json!({
            "type": "object",
            "properties": {
                "path": { "type": "string" },
                "pattern": { "type": "string" }
            },
            "required": ["pattern"]
        }),
    }
}

fn canonical_cwd(context: &ToolContext) -> Result<PathBuf, ToolError> {
    Ok(context.cwd.canonicalize()?)
}

fn resolve_existing_path(context: &ToolContext, path: &str) -> Result<PathBuf, ToolError> {
    let requested_path = Path::new(path);
    if requested_path.is_absolute() {
        return Err(ToolError::PathEscapesCwd(requested_path.to_path_buf()));
    }
    let cwd = canonical_cwd(context)?;
    let resolved = cwd.join(path).canonicalize()?;
    if resolved.starts_with(&cwd) {
        Ok(resolved)
    } else {
        Err(ToolError::PathEscapesCwd(PathBuf::from(path)))
    }
}

fn resolve_write_path(context: &ToolContext, path: &str) -> Result<PathBuf, ToolError> {
    let cwd = canonical_cwd(context)?;
    let normalized = normalize_under_cwd(&cwd, Path::new(path))?;
    let canonical = canonicalize_existing_prefix(&normalized)?;
    if canonical.starts_with(&cwd) {
        return Ok(canonical);
    }
    Err(ToolError::PathEscapesCwd(PathBuf::from(path)))
}

fn canonicalize_existing_prefix(path: &Path) -> Result<PathBuf, ToolError> {
    if path.exists() {
        return Ok(path.canonicalize()?);
    }

    let mut ancestor = path;
    let mut missing_components = Vec::new();
    while !ancestor.exists() {
        let Some(file_name) = ancestor.file_name() else {
            return Ok(path.to_path_buf());
        };
        missing_components.push(file_name.to_owned());
        let Some(parent) = ancestor.parent() else {
            return Ok(path.to_path_buf());
        };
        ancestor = parent;
    }

    let mut canonical = ancestor.canonicalize()?;
    for component in missing_components.iter().rev() {
        canonical.push(component);
    }
    Ok(canonical)
}

fn normalize_under_cwd(cwd: &Path, path: &Path) -> Result<PathBuf, ToolError> {
    let mut normalized = cwd.to_path_buf();
    for component in path.components() {
        match component {
            Component::Prefix(_) | Component::RootDir => {
                return Err(ToolError::PathEscapesCwd(path.to_path_buf()));
            }
            Component::CurDir => {}
            Component::Normal(part) => normalized.push(part),
            Component::ParentDir => {
                if normalized == cwd {
                    return Err(ToolError::PathEscapesCwd(path.to_path_buf()));
                }
                normalized.pop();
            }
        }
    }
    Ok(normalized)
}

fn sorted_walk(root: PathBuf) -> Result<Vec<walkdir::DirEntry>, ToolError> {
    let mut entries = Vec::new();
    for entry in WalkDir::new(root) {
        entries.push(entry?);
    }
    entries.sort_by(|left, right| path_cmp(left.path(), right.path()));
    Ok(entries)
}

fn path_cmp(left: &Path, right: &Path) -> Ordering {
    left.to_string_lossy().cmp(&right.to_string_lossy())
}

// FindTool intentionally supports only exact file-name matches and '*' wildcards
// against the file name, not full-path glob expressions.
fn wildcard_matches(file_name: &OsStr, pattern: &str) -> bool {
    let file_name = file_name.to_string_lossy();
    if !pattern.contains('*') {
        return file_name == pattern;
    }

    let mut remainder = file_name.as_ref();
    let mut parts = pattern.split('*').peekable();
    let starts_with_wildcard = pattern.starts_with('*');
    let ends_with_wildcard = pattern.ends_with('*');

    if let Some(first) = parts.next() {
        if !first.is_empty() {
            if !remainder.starts_with(first) {
                return false;
            }
            remainder = &remainder[first.len()..];
        } else if !starts_with_wildcard {
            return false;
        }
    }

    while let Some(part) = parts.next() {
        if part.is_empty() {
            continue;
        }
        if parts.peek().is_none() && !ends_with_wildcard {
            return remainder.ends_with(part);
        }
        let Some(index) = remainder.find(part) else {
            return false;
        };
        remainder = &remainder[index + part.len()..];
    }

    true
}

fn relative_display(cwd: &Path, path: &Path) -> String {
    path.strip_prefix(cwd)
        .unwrap_or(path)
        .to_string_lossy()
        .trim_start_matches('/')
        .to_owned()
}
