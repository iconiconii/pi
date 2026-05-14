#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use pi_ai_types::{
    content::{AssistantContentPart, ToolResultContentPart, UserContent, UserContentPart},
    message::{AiMessage, UserMessage},
    tool::ToolCall,
};
use pi_session::{CompactionEntry, SessionEntry, SessionError};
use serde_json::Value;

use crate::AppCoreError;

const DEFAULT_RESERVE_TOKENS: u64 = 16_384;
const DEFAULT_KEEP_RECENT_TOKENS: u64 = 20_000;
const TOOL_RESULT_MAX_CHARS: usize = 2_000;
const IMAGE_TOKEN_ESTIMATE: u64 = 1_200;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompactionSettings {
    pub enabled: bool,
    pub reserve_tokens: u64,
    pub keep_recent_tokens: u64,
}

impl Default for CompactionSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            reserve_tokens: DEFAULT_RESERVE_TOKENS,
            keep_recent_tokens: DEFAULT_KEEP_RECENT_TOKENS,
        }
    }
}

impl CompactionSettings {
    #[must_use]
    pub fn normalized(
        enabled: Option<bool>,
        reserve_tokens: Option<u64>,
        keep_recent_tokens: Option<u64>,
    ) -> Self {
        let mut settings = Self::default();
        if let Some(enabled) = enabled {
            settings.enabled = enabled;
        }
        if let Some(reserve_tokens) = reserve_tokens {
            settings.reserve_tokens = reserve_tokens;
        }
        if let Some(keep_recent_tokens) = keep_recent_tokens {
            settings.keep_recent_tokens = keep_recent_tokens;
        }
        settings
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CompactionFileOps {
    pub read_files: Vec<String>,
    pub modified_files: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CompactionPreparation {
    pub first_kept_entry_id: String,
    pub messages_to_summarize: Vec<AiMessage>,
    pub turn_prefix_messages: Vec<AiMessage>,
    pub is_split_turn: bool,
    pub tokens_before: u64,
    pub previous_summary: Option<String>,
    pub file_ops: CompactionFileOps,
    pub settings: CompactionSettings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CutPoint {
    pub first_kept_entry_index: usize,
    pub turn_start_index: Option<usize>,
    pub is_split_turn: bool,
}

#[must_use]
pub fn estimate_tokens(message: &AiMessage) -> u64 {
    match message {
        AiMessage::User(user) => estimate_text_tokens(&user_text(user)),
        AiMessage::Assistant(assistant) => {
            let chars: u64 = assistant
                .content
                .iter()
                .map(|part| match part {
                    AssistantContentPart::Text { text, .. } => text.len() as u64,
                    AssistantContentPart::Thinking { thinking, .. } => thinking.len() as u64,
                    AssistantContentPart::ToolCall(tool_call) => {
                        estimate_tool_call_chars(tool_call)
                    }
                })
                .sum();
            chars.div_ceil(4)
        }
        AiMessage::ToolResult(tool_result) => {
            let chars: u64 = tool_result
                .content
                .iter()
                .map(|part| match part {
                    ToolResultContentPart::Text { text, .. } => text.len() as u64,
                    ToolResultContentPart::Image { .. } => IMAGE_TOKEN_ESTIMATE * 4,
                })
                .sum();
            chars.div_ceil(4)
        }
    }
}

#[must_use]
pub fn estimate_context_tokens(messages: &[AiMessage]) -> u64 {
    messages.iter().map(estimate_tokens).sum()
}

#[must_use]
pub fn find_cut_point(
    entries: &[SessionEntry],
    start_index: usize,
    keep_recent_tokens: u64,
) -> CutPoint {
    let end_index = entries.len();
    let valid_cut_points: Vec<usize> = (start_index..end_index)
        .filter(|&index| is_valid_cut_point(&entries[index]))
        .collect();

    if valid_cut_points.is_empty() {
        return CutPoint {
            first_kept_entry_index: start_index,
            turn_start_index: None,
            is_split_turn: false,
        };
    }

    let mut accumulated_tokens = 0;
    let mut semantic_cut_index = valid_cut_points[0];

    for index in (start_index..end_index).rev() {
        let Some(message) = context_message_without_compaction(&entries[index]) else {
            continue;
        };
        accumulated_tokens += estimate_tokens(&message);
        if accumulated_tokens >= keep_recent_tokens {
            semantic_cut_index = valid_cut_points
                .iter()
                .copied()
                .find(|valid_index| *valid_index >= index)
                .unwrap_or(valid_cut_points[0]);
            break;
        }
    }

    let mut first_kept_entry_index = semantic_cut_index;

    while first_kept_entry_index > start_index {
        let previous_index = first_kept_entry_index - 1;
        if matches!(entries[previous_index], SessionEntry::Compaction(_))
            || context_message_without_compaction(&entries[previous_index]).is_some()
        {
            break;
        }
        first_kept_entry_index = previous_index;
    }

    let turn_start_index = if starts_turn(&entries[semantic_cut_index]) {
        None
    } else {
        find_turn_start_index(entries, semantic_cut_index, start_index)
    };

    CutPoint {
        first_kept_entry_index,
        turn_start_index,
        is_split_turn: turn_start_index.is_some(),
    }
}

/// Prepares a compaction plan for the active branch entries.
///
/// # Errors
///
/// Returns [`AppCoreError`] if the branch entries contain an invalid compaction boundary.
pub fn prepare_compaction(
    entries: &[SessionEntry],
    settings: CompactionSettings,
) -> Result<Option<CompactionPreparation>, AppCoreError> {
    if !settings.enabled {
        return Ok(None);
    }

    if matches!(entries.last(), Some(SessionEntry::Compaction(_))) {
        return Ok(None);
    }

    let tokens_before = estimate_context_tokens(&active_context_messages(entries)?);

    let previous_compaction = latest_compaction(entries);
    let previous_summary = previous_compaction.map(|(_, compaction)| compaction.summary.clone());
    let boundary_start = match previous_compaction {
        Some((_, compaction)) => compaction_boundary_start(entries, compaction)?,
        None => 0,
    };

    let cut_point = find_cut_point(entries, boundary_start, settings.keep_recent_tokens);
    let Some(first_kept_entry_id) = entry_id(&entries[cut_point.first_kept_entry_index]) else {
        return Ok(None);
    };

    let history_end = cut_point
        .turn_start_index
        .unwrap_or(cut_point.first_kept_entry_index);
    let messages_to_summarize = entries[boundary_start..history_end]
        .iter()
        .filter_map(context_message_without_compaction)
        .collect::<Vec<_>>();

    let turn_prefix_messages = if let Some(turn_start_index) = cut_point.turn_start_index {
        entries[turn_start_index..cut_point.first_kept_entry_index]
            .iter()
            .filter_map(context_message_without_compaction)
            .collect()
    } else {
        Vec::new()
    };

    if messages_to_summarize.is_empty() && turn_prefix_messages.is_empty() {
        return Ok(None);
    }

    let mut file_ops = FileOpsAccumulator::default();
    if let Some((_, compaction)) = previous_compaction {
        file_ops.extend_from_details(compaction);
    }
    file_ops.extend_from_messages(&messages_to_summarize);
    file_ops.extend_from_messages(&turn_prefix_messages);

    Ok(Some(CompactionPreparation {
        first_kept_entry_id: first_kept_entry_id.to_owned(),
        messages_to_summarize,
        turn_prefix_messages,
        is_split_turn: cut_point.is_split_turn,
        tokens_before,
        previous_summary,
        file_ops: file_ops.finish(),
        settings,
    }))
}

#[must_use]
pub fn serialize_conversation(messages: &[AiMessage]) -> String {
    let mut parts = Vec::new();

    for message in messages {
        match message {
            AiMessage::User(user) => {
                let text = user_text(user);
                if !text.is_empty() {
                    parts.push(format!("[User]: {text}"));
                }
            }
            AiMessage::Assistant(assistant) => {
                let mut text_parts = Vec::new();
                let mut thinking_parts = Vec::new();
                let mut tool_calls = Vec::new();

                for part in &assistant.content {
                    match part {
                        AssistantContentPart::Text { text, .. } => text_parts.push(text.as_str()),
                        AssistantContentPart::Thinking { thinking, .. } => {
                            thinking_parts.push(thinking.as_str());
                        }
                        AssistantContentPart::ToolCall(tool_call) => {
                            tool_calls.push(format_tool_call(tool_call));
                        }
                    }
                }

                if !thinking_parts.is_empty() {
                    parts.push(format!(
                        "[Assistant thinking]: {}",
                        thinking_parts.join("\n")
                    ));
                }
                if !text_parts.is_empty() {
                    parts.push(format!("[Assistant]: {}", text_parts.join("\n")));
                }
                if !tool_calls.is_empty() {
                    parts.push(format!("[Assistant tool calls]: {}", tool_calls.join("; ")));
                }
            }
            AiMessage::ToolResult(tool_result) => {
                let text = tool_result
                    .content
                    .iter()
                    .filter_map(|part| match part {
                        ToolResultContentPart::Text { text, .. } => Some(text.as_str()),
                        ToolResultContentPart::Image { .. } => None,
                    })
                    .collect::<Vec<_>>()
                    .join("");
                if !text.is_empty() {
                    parts.push(format!(
                        "[Tool result]: {}",
                        truncate_for_summary(&text, TOOL_RESULT_MAX_CHARS)
                    ));
                }
            }
        }
    }

    parts.join("\n\n")
}

fn estimate_text_tokens(text: &str) -> u64 {
    (text.len() as u64).div_ceil(4)
}

fn estimate_tool_call_chars(tool_call: &ToolCall) -> u64 {
    tool_call.name.len() as u64
        + serde_json::to_string(&tool_call.arguments).map_or(0, |arguments| arguments.len() as u64)
}

fn user_text(user: &UserMessage) -> String {
    match &user.content {
        UserContent::Text(text) => text.clone(),
        UserContent::Parts(parts) => parts
            .iter()
            .filter_map(|part| match part {
                UserContentPart::Text { text, .. } => Some(text.as_str()),
                UserContentPart::Image { .. } => None,
            })
            .collect::<Vec<_>>()
            .join(""),
    }
}

fn latest_compaction(entries: &[SessionEntry]) -> Option<(usize, &CompactionEntry)> {
    entries
        .iter()
        .enumerate()
        .rev()
        .find_map(|(index, entry)| match entry {
            SessionEntry::Compaction(compaction) => Some((index, compaction)),
            SessionEntry::Session(_)
            | SessionEntry::Message(_)
            | SessionEntry::BranchSummary(_)
            | SessionEntry::Label(_)
            | SessionEntry::ModelChange(_)
            | SessionEntry::ThinkingLevelChange(_)
            | SessionEntry::SessionInfo(_)
            | SessionEntry::Custom(_)
            | SessionEntry::CustomMessage(_) => None,
        })
}

fn compaction_boundary_start(
    entries: &[SessionEntry],
    compaction: &CompactionEntry,
) -> Result<usize, AppCoreError> {
    entries
        .iter()
        .position(|entry| entry_id(entry) == Some(compaction.first_kept_entry_id.as_str()))
        .ok_or_else(|| {
            SessionError::CompactionBoundaryMissing {
                compaction_id: compaction.id.clone(),
                first_kept_entry_id: compaction.first_kept_entry_id.clone(),
            }
            .into()
        })
}

fn active_context_messages(entries: &[SessionEntry]) -> Result<Vec<AiMessage>, AppCoreError> {
    let Some((compaction_index, compaction)) = latest_compaction(entries) else {
        return Ok(entries.iter().filter_map(context_message).collect());
    };

    let first_kept_index = compaction_boundary_start(entries, compaction)?;
    let mut messages = vec![compaction_context_message(compaction)];
    messages.extend(
        entries[first_kept_index..compaction_index]
            .iter()
            .filter_map(context_message),
    );
    messages.extend(
        entries[(compaction_index + 1)..]
            .iter()
            .filter_map(context_message),
    );
    Ok(messages)
}

fn context_message(entry: &SessionEntry) -> Option<AiMessage> {
    match entry {
        SessionEntry::Message(message) => Some(message.message.clone()),
        SessionEntry::BranchSummary(summary) => Some(user_context_message(format!(
            "Branch summary: {}",
            summary.summary
        ))),
        SessionEntry::Compaction(compaction) => Some(compaction_context_message(compaction)),
        SessionEntry::CustomMessage(entry) => {
            custom_message_text(&entry.content).map(user_context_message)
        }
        SessionEntry::Session(_)
        | SessionEntry::Label(_)
        | SessionEntry::ModelChange(_)
        | SessionEntry::ThinkingLevelChange(_)
        | SessionEntry::SessionInfo(_)
        | SessionEntry::Custom(_) => None,
    }
}

fn context_message_without_compaction(entry: &SessionEntry) -> Option<AiMessage> {
    match entry {
        SessionEntry::Compaction(_) => None,
        _ => context_message(entry),
    }
}

fn compaction_context_message(compaction: &CompactionEntry) -> AiMessage {
    user_context_message(format!(
        "Compaction summary (tokens before: {}): {}",
        compaction.tokens_before, compaction.summary
    ))
}

fn user_context_message(text: String) -> AiMessage {
    AiMessage::User(UserMessage {
        content: UserContent::Text(text),
        timestamp: 0,
    })
}

fn custom_message_text(content: &Value) -> Option<String> {
    match content {
        Value::String(text) => Some(text.clone()),
        Value::Array(parts) => {
            let mut text_parts = Vec::with_capacity(parts.len());
            for part in parts {
                let Value::Object(object) = part else {
                    return None;
                };
                let Some(Value::String(part_type)) = object.get("type") else {
                    return None;
                };
                if part_type != "text" {
                    return None;
                }
                let Some(Value::String(text)) = object.get("text") else {
                    return None;
                };
                text_parts.push(text.as_str());
            }
            Some(text_parts.join("\n"))
        }
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::Object(_) => None,
    }
}

fn is_valid_cut_point(entry: &SessionEntry) -> bool {
    match entry {
        SessionEntry::Message(message) => {
            matches!(
                &message.message,
                AiMessage::User(_) | AiMessage::Assistant(_)
            )
        }
        SessionEntry::BranchSummary(_) | SessionEntry::CustomMessage(_) => true,
        SessionEntry::Session(_)
        | SessionEntry::Compaction(_)
        | SessionEntry::Label(_)
        | SessionEntry::ModelChange(_)
        | SessionEntry::ThinkingLevelChange(_)
        | SessionEntry::SessionInfo(_)
        | SessionEntry::Custom(_) => false,
    }
}

fn starts_turn(entry: &SessionEntry) -> bool {
    match entry {
        SessionEntry::Message(message) => matches!(&message.message, AiMessage::User(_)),
        SessionEntry::BranchSummary(_) | SessionEntry::CustomMessage(_) => true,
        SessionEntry::Session(_)
        | SessionEntry::Compaction(_)
        | SessionEntry::Label(_)
        | SessionEntry::ModelChange(_)
        | SessionEntry::ThinkingLevelChange(_)
        | SessionEntry::SessionInfo(_)
        | SessionEntry::Custom(_) => false,
    }
}

fn find_turn_start_index(
    entries: &[SessionEntry],
    entry_index: usize,
    start_index: usize,
) -> Option<usize> {
    (start_index..=entry_index)
        .rev()
        .find(|&index| starts_turn(&entries[index]))
}

fn entry_id(entry: &SessionEntry) -> Option<&str> {
    match entry {
        SessionEntry::Session(_) => None,
        SessionEntry::Message(entry) => Some(entry.id.as_str()),
        SessionEntry::Compaction(entry) => Some(entry.id.as_str()),
        SessionEntry::BranchSummary(entry) => Some(entry.id.as_str()),
        SessionEntry::Label(entry) => Some(entry.id.as_str()),
        SessionEntry::ModelChange(entry) => Some(entry.id.as_str()),
        SessionEntry::ThinkingLevelChange(entry) => Some(entry.id.as_str()),
        SessionEntry::SessionInfo(entry) => Some(entry.id.as_str()),
        SessionEntry::Custom(entry) => Some(entry.id.as_str()),
        SessionEntry::CustomMessage(entry) => Some(entry.id.as_str()),
    }
}

#[derive(Debug, Default)]
struct FileOpsAccumulator {
    read_files: BTreeSet<String>,
    modified_files: BTreeSet<String>,
}

impl FileOpsAccumulator {
    fn extend_from_details(&mut self, compaction: &CompactionEntry) {
        if compaction.from_hook == Some(true) {
            return;
        }
        let Some(Value::Object(details)) = &compaction.details else {
            return;
        };
        self.extend_paths(details.get("readFiles"), false);
        self.extend_paths(details.get("modifiedFiles"), true);
    }

    fn extend_from_messages(&mut self, messages: &[AiMessage]) {
        for message in messages {
            let AiMessage::Assistant(assistant) = message else {
                continue;
            };
            for part in &assistant.content {
                let AssistantContentPart::ToolCall(tool_call) = part else {
                    continue;
                };
                let Some(path) = tool_call.arguments.get("path").and_then(Value::as_str) else {
                    continue;
                };
                match tool_call.name.as_str() {
                    "read" if !self.modified_files.contains(path) => {
                        self.read_files.insert(path.to_owned());
                    }
                    "write" | "edit" => {
                        self.read_files.remove(path);
                        self.modified_files.insert(path.to_owned());
                    }
                    _ => {}
                }
            }
        }
    }

    fn finish(self) -> CompactionFileOps {
        let FileOpsAccumulator {
            read_files,
            modified_files,
        } = self;
        let mut read_files: Vec<_> = read_files
            .into_iter()
            .filter(|path| !modified_files.contains(path))
            .collect();
        let modified_files: Vec<_> = modified_files.into_iter().collect();
        read_files.sort();
        CompactionFileOps {
            read_files,
            modified_files,
        }
    }

    fn extend_paths(&mut self, value: Option<&Value>, modified: bool) {
        let Some(Value::Array(paths)) = value else {
            return;
        };
        for path in paths.iter().filter_map(Value::as_str) {
            if modified {
                self.read_files.remove(path);
                self.modified_files.insert(path.to_owned());
            } else if !self.modified_files.contains(path) {
                self.read_files.insert(path.to_owned());
            }
        }
    }
}

fn format_tool_call(tool_call: &ToolCall) -> String {
    let mut arguments: Vec<_> = tool_call.arguments.iter().collect();
    arguments.sort_by_key(|(left, _)| *left);
    let rendered_arguments = arguments
        .into_iter()
        .map(|(key, value)| format!("{key}={value}"))
        .collect::<Vec<_>>()
        .join(", ");
    format!("{}({rendered_arguments})", tool_call.name)
}

fn truncate_for_summary(text: &str, max_chars: usize) -> String {
    let char_count = text.chars().count();
    if char_count <= max_chars {
        return text.to_owned();
    }
    let truncated_chars = char_count - max_chars;
    let cutoff = text
        .char_indices()
        .nth(max_chars)
        .map_or(text.len(), |(index, _)| index);
    format!(
        "{}\n\n[... {truncated_chars} more characters truncated]",
        &text[..cutoff]
    )
}

#[cfg(test)]
mod tests {
    use super::CompactionSettings;

    #[test]
    fn settings_defaults_and_overrides_live_in_app_core() {
        let settings = CompactionSettings::normalized(Some(false), Some(512), None);

        assert_eq!(
            settings,
            CompactionSettings {
                enabled: false,
                reserve_tokens: 512,
                keep_recent_tokens: 20_000,
            }
        );
    }
}
