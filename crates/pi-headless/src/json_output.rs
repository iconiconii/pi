#![forbid(unsafe_code)]

use std::path::Path;

use pi_agent_runtime::{RuntimeError, RuntimeEvent};
use serde::Serialize;

use crate::{HeadlessError, HeadlessWriter};

#[derive(Debug)]
pub struct JsonSession<'a> {
    pub id: &'a str,
    pub path: Option<&'a Path>,
    pub ephemeral: bool,
}

#[derive(Debug)]
pub struct JsonResult<'a> {
    pub success: bool,
    pub session_id: Option<&'a str>,
}

#[derive(Serialize)]
struct SessionEnvelope<'a> {
    #[serde(rename = "type")]
    envelope_type: &'static str,
    id: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    path: Option<String>,
    ephemeral: bool,
}

#[derive(Serialize)]
struct EventEnvelope<'a> {
    #[serde(rename = "type")]
    envelope_type: &'static str,
    event: &'a RuntimeEvent,
}

#[derive(Serialize)]
struct ResultEnvelope<'a> {
    #[serde(rename = "type")]
    envelope_type: &'static str,
    success: bool,
    #[serde(rename = "sessionId", skip_serializing_if = "Option::is_none")]
    session_id: Option<&'a str>,
}

#[derive(Serialize)]
struct ErrorEnvelope<'a> {
    #[serde(rename = "type")]
    envelope_type: &'static str,
    message: String,
    code: &'a str,
}

/// Writes a session metadata JSONL envelope to stdout.
///
/// # Errors
///
/// Returns an error if serialization fails or stdout cannot be written.
pub fn write_session(
    writer: &mut impl HeadlessWriter,
    session: &JsonSession<'_>,
) -> Result<(), HeadlessError> {
    write_json_line(
        writer,
        &SessionEnvelope {
            envelope_type: "session",
            id: session.id,
            path: session.path.map(|path| path.to_string_lossy().into_owned()),
            ephemeral: session.ephemeral,
        },
    )
}

/// Writes a runtime event JSONL envelope to stdout.
///
/// # Errors
///
/// Returns an error if serialization fails or stdout cannot be written.
pub fn write_event(
    writer: &mut impl HeadlessWriter,
    event: &RuntimeEvent,
) -> Result<(), HeadlessError> {
    write_json_line(
        writer,
        &EventEnvelope {
            envelope_type: "event",
            event,
        },
    )
}

/// Writes a run result JSONL envelope to stdout.
///
/// # Errors
///
/// Returns an error if serialization fails or stdout cannot be written.
pub fn write_result(
    writer: &mut impl HeadlessWriter,
    result: &JsonResult<'_>,
) -> Result<(), HeadlessError> {
    write_json_line(
        writer,
        &ResultEnvelope {
            envelope_type: "result",
            success: result.success,
            session_id: result.session_id,
        },
    )
}

/// Writes a headless error JSONL envelope to stdout.
///
/// JSON mode keeps diagnostics on stdout only when they are wrapped in a JSON envelope.
///
/// # Errors
///
/// Returns an error if serialization fails or stdout cannot be written.
pub fn write_error(
    writer: &mut impl HeadlessWriter,
    error: &HeadlessError,
) -> Result<(), HeadlessError> {
    write_json_line(
        writer,
        &ErrorEnvelope {
            envelope_type: "error",
            message: error_message(error),
            code: error_code(error),
        },
    )
}

#[must_use]
pub fn error_code(error: &HeadlessError) -> &'static str {
    match error {
        HeadlessError::Auth(_) => "auth",
        HeadlessError::ModelResolver(_) => "model_resolver",
        HeadlessError::Provider(error) => error.kind(),
        HeadlessError::InvalidProviderSelection => "invalid_provider_selection",
        HeadlessError::MissingModel => "missing_model",
        HeadlessError::PromptInputFileRead { .. } => "prompt_input_file_read",
        HeadlessError::PromptInputPathIsDirectory { .. } => "prompt_input_path_is_directory",
        HeadlessError::PromptInputPathNotRelative { .. } => "prompt_input_path_not_relative",
        HeadlessError::PromptInputFileUtf8 { .. } => "prompt_input_file_utf8",
        HeadlessError::ContextFileRead { .. } => "context_file_read",
        HeadlessError::ContextDirectoryRead { .. } => "context_directory_read",
        HeadlessError::AmbiguousSessionId { .. } => "ambiguous_session_id",
        HeadlessError::SessionIdNotFound { .. } => "session_id_not_found",
        HeadlessError::NoSessions { .. } => "no_sessions",
        HeadlessError::InvalidSessionSelector { .. } => "invalid_session_selector",
        HeadlessError::ToolsAllowlistConflict => "tools_allowlist_conflict",
        HeadlessError::UnknownToolName { .. } => "unknown_tool_name",
        HeadlessError::Runtime(error) => runtime_error_code(error),
        HeadlessError::Session(_) => "session",
        HeadlessError::Io(_) => "io",
        HeadlessError::Json(_) => "json",
    }
}

fn runtime_error_code(error: &RuntimeError) -> &'static str {
    match error {
        RuntimeError::Session(_) => "runtime_session",
        RuntimeError::Provider(error) => error.kind(),
        RuntimeError::EventSink { .. } => "runtime_event_sink",
        RuntimeError::MaxToolIterations { .. } => "max_tool_iterations",
        RuntimeError::Aborted => "aborted",
    }
}

fn error_message(error: &HeadlessError) -> String {
    match error {
        HeadlessError::Provider(error) | HeadlessError::Runtime(RuntimeError::Provider(error)) => {
            error.message()
        }
        _ => error.to_string(),
    }
}

fn write_json_line(
    writer: &mut impl HeadlessWriter,
    value: &impl Serialize,
) -> Result<(), HeadlessError> {
    let mut line = serde_json::to_vec(value)?;
    line.push(b'\n');
    writer.stdout(&line)?;

    Ok(())
}
