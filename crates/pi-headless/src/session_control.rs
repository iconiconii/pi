use std::{fmt::Write as _, fs, path::PathBuf, time::SystemTime};

use pi_ai_types::{
    content::{AssistantContentPart, ToolResultContentPart, UserContent, UserContentPart},
    message::AiMessage,
};
use pi_session::{
    SessionEntry, SessionInfoEntry, SessionStore, SessionSummary, list_sessions, resolve_session,
};
use serde_json::json;

use crate::{ExportFormat, HeadlessError, HeadlessWriter};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionDetails {
    pub summary: SessionSummary,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SessionExport {
    pub summary: SessionSummary,
    pub entries: Vec<SessionEntry>,
}

/// Loads session summaries for a session directory.
///
/// # Errors
///
/// Returns an error when the session directory cannot be read.
pub fn load_session_list(
    session_dir: impl AsRef<std::path::Path>,
) -> Result<Vec<SessionSummary>, HeadlessError> {
    Ok(list_sessions(session_dir)?)
}

/// Loads metadata for one selected session.
///
/// # Errors
///
/// Returns an error when the selector cannot be resolved or the session cannot be read.
pub fn load_session_details(
    session_dir: impl AsRef<std::path::Path>,
    selector: &str,
) -> Result<SessionDetails, HeadlessError> {
    let path = resolve_session(session_dir, selector)?;
    let store = SessionStore::open(&path)?;
    let modified_at = fs::metadata(&path)?.modified()?;

    Ok(SessionDetails {
        summary: summarize_store(path, &store, modified_at)?,
    })
}

/// Loads active-branch export data for one selected session.
///
/// # Errors
///
/// Returns an error when the selector cannot be resolved, the session cannot be read,
/// or the active branch has no entries.
pub fn load_session_export(
    session_dir: impl AsRef<std::path::Path>,
    selector: &str,
) -> Result<SessionExport, HeadlessError> {
    let path = resolve_session(session_dir, selector)?;
    let store = SessionStore::open(&path)?;
    let modified_at = fs::metadata(&path)?.modified()?;
    let entries = store.active_branch_entries()?;

    if entries.is_empty() {
        return Err(HeadlessError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "empty session cannot be exported",
        )));
    }

    Ok(SessionExport {
        summary: summarize_store(path, &store, modified_at)?,
        entries,
    })
}

/// Writes a human-readable session list.
///
/// # Errors
///
/// Returns an error when stdout cannot be written.
pub fn write_session_list_text(
    writer: &mut impl HeadlessWriter,
    sessions: &[SessionSummary],
) -> Result<(), HeadlessError> {
    let mut output = String::from("id messages cwd path\n");
    for session in sessions {
        let _ = writeln!(
            output,
            "{} {} {} {}",
            session.id,
            session.message_count,
            session.cwd,
            session.path.display()
        );
    }
    writer.stdout(output.as_bytes())?;
    Ok(())
}

/// Writes a machine-readable session list.
///
/// # Errors
///
/// Returns an error when JSON serialization fails or stdout cannot be written.
pub fn write_session_list_json(
    writer: &mut impl HeadlessWriter,
    sessions: &[SessionSummary],
) -> Result<(), HeadlessError> {
    let mut line = serde_json::to_vec(&json!({
        "type": "session_list",
        "sessions": sessions.iter().map(summary_json).collect::<Vec<_>>(),
    }))?;
    line.push(b'\n');
    writer.stdout(&line)?;
    Ok(())
}

/// Writes machine-readable session metadata.
///
/// # Errors
///
/// Returns an error when JSON serialization fails or stdout cannot be written.
pub fn write_session_show_json(
    writer: &mut impl HeadlessWriter,
    details: &SessionDetails,
) -> Result<(), HeadlessError> {
    let mut line = serde_json::to_vec(&json!({
        "type": "session",
        "session": summary_json(&details.summary),
    }))?;
    line.push(b'\n');
    writer.stdout(&line)?;
    Ok(())
}

/// Writes human-readable session metadata.
///
/// # Errors
///
/// Returns an error when stdout cannot be written.
pub fn write_session_show_text(
    writer: &mut impl HeadlessWriter,
    details: &SessionDetails,
) -> Result<(), HeadlessError> {
    let session = &details.summary;
    let output = format!(
        concat!("Session: {}\n", "Path: {}\n", "Cwd: {}\n", "Messages: {}\n",),
        session.id,
        session.path.display(),
        session.cwd,
        session.message_count,
    );
    writer.stdout(output.as_bytes())?;
    Ok(())
}

/// Writes a deterministic text export for a session active branch.
///
/// # Errors
///
/// Returns an error when stdout cannot be written.
pub fn write_session_export_text(
    writer: &mut impl HeadlessWriter,
    export: &SessionExport,
) -> Result<(), HeadlessError> {
    let output = session_export_text(export);
    writer.stdout(output.as_bytes())?;
    Ok(())
}

/// Writes a JSON envelope containing a deterministic text export payload.
///
/// # Errors
///
/// Returns an error when JSON serialization fails or stdout cannot be written.
pub fn write_session_export_text_json(
    writer: &mut impl HeadlessWriter,
    export: &SessionExport,
) -> Result<(), HeadlessError> {
    let mut line = serde_json::to_vec(&json!({
        "type": "session_export",
        "format": ExportFormat::Text.as_str(),
        "session": summary_json(&export.summary),
        "content": session_export_text(export),
    }))?;
    line.push(b'\n');
    writer.stdout(&line)?;
    Ok(())
}

/// Writes a JSON export for a session active branch.
///
/// # Errors
///
/// Returns an error when JSON serialization fails or stdout cannot be written.
pub fn write_session_export_json(
    writer: &mut impl HeadlessWriter,
    export: &SessionExport,
) -> Result<(), HeadlessError> {
    let mut line = serde_json::to_vec(&json!({
        "type": "session_export",
        "format": ExportFormat::Json.as_str(),
        "session": summary_json(&export.summary),
        "entries": export.entries,
    }))?;
    line.push(b'\n');
    writer.stdout(&line)?;
    Ok(())
}

fn session_export_text(export: &SessionExport) -> String {
    let mut output = format!("# Session {}\n", export.summary.id);
    for entry in &export.entries {
        let SessionEntry::Message(message) = entry else {
            continue;
        };
        let role = message_role(&message.message);
        let text = message_text(&message.message);
        let _ = write!(output, "\n## {role}\n{text}\n");
    }
    output
}

fn summarize_store(
    path: PathBuf,
    store: &SessionStore,
    modified_at: SystemTime,
) -> Result<SessionSummary, HeadlessError> {
    Ok(SessionSummary {
        id: store.header().id.clone(),
        path,
        cwd: store.header().cwd.clone(),
        created_at: store.header().timestamp.clone(),
        modified_at,
        message_count: store.active_messages()?.len(),
        name: latest_session_name(store.entries()),
    })
}

fn latest_session_name(entries: &[SessionEntry]) -> Option<String> {
    entries.iter().rev().find_map(|entry| match entry {
        SessionEntry::SessionInfo(SessionInfoEntry { name, .. }) => name.clone(),
        SessionEntry::Session(_)
        | SessionEntry::Message(_)
        | SessionEntry::Compaction(_)
        | SessionEntry::BranchSummary(_)
        | SessionEntry::Label(_)
        | SessionEntry::ModelChange(_)
        | SessionEntry::ThinkingLevelChange(_)
        | SessionEntry::Custom(_)
        | SessionEntry::CustomMessage(_) => None,
    })
}

fn summary_json(summary: &SessionSummary) -> serde_json::Value {
    json!({
        "id": summary.id,
        "path": summary.path,
        "cwd": summary.cwd,
        "createdAt": summary.created_at,
        "modifiedAt": system_time_millis(summary.modified_at),
        "messageCount": summary.message_count,
        "name": summary.name,
    })
}

fn system_time_millis(time: SystemTime) -> u128 {
    time.duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |duration| duration.as_millis())
}

fn message_role(message: &AiMessage) -> &'static str {
    match message {
        AiMessage::User(_) => "user",
        AiMessage::Assistant(_) => "assistant",
        AiMessage::ToolResult(_) => "tool",
    }
}

fn message_text(message: &AiMessage) -> String {
    match message {
        AiMessage::User(message) => user_content_text(&message.content),
        AiMessage::Assistant(message) => message
            .content
            .iter()
            .filter_map(|part| match part {
                AssistantContentPart::Text { text, .. } => Some(text.as_str()),
                AssistantContentPart::Thinking { .. } | AssistantContentPart::ToolCall(_) => None,
            })
            .collect::<Vec<_>>()
            .join("\n"),
        AiMessage::ToolResult(message) => message
            .content
            .iter()
            .filter_map(|part| match part {
                ToolResultContentPart::Text { text, .. } => Some(text.as_str()),
                ToolResultContentPart::Image { .. } => None,
            })
            .collect::<Vec<_>>()
            .join("\n"),
    }
}

fn user_content_text(content: &UserContent) -> String {
    match content {
        UserContent::Text(text) => text.clone(),
        UserContent::Parts(parts) => parts
            .iter()
            .filter_map(|part| match part {
                UserContentPart::Text { text, .. } => Some(text.as_str()),
                UserContentPart::Image { .. } => None,
            })
            .collect::<Vec<_>>()
            .join("\n"),
    }
}
