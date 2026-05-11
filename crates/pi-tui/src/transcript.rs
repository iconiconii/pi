#![forbid(unsafe_code)]

use pi_ai_types::{
    content::{AssistantContentPart, ToolResultContentPart, UserContent, UserContentPart},
    message::AiMessage,
};

#[derive(Debug, Default, Clone, Eq, PartialEq)]
pub struct Transcript {
    entries: Vec<TranscriptEntry>,
    entry_versions: Vec<u64>,
    changes: Vec<TranscriptChange>,
    version: u64,
}

impl Transcript {
    #[must_use]
    pub(crate) fn from_messages(messages: &[AiMessage]) -> Self {
        let mut transcript = Self::default();

        for message in messages {
            transcript.push_message(message);
        }

        transcript
    }

    #[must_use]
    pub fn entries(&self) -> &[TranscriptEntry] {
        &self.entries
    }

    #[must_use]
    pub(crate) fn entry_versions(&self) -> &[u64] {
        &self.entry_versions
    }

    #[must_use]
    pub(crate) const fn version(&self) -> u64 {
        self.version
    }

    #[must_use]
    pub(crate) fn first_changed_index_since(&self, version: u64) -> Option<usize> {
        let first_change = self
            .changes
            .partition_point(|change| change.version <= version);
        self.changes[first_change..]
            .iter()
            .map(|change| change.index)
            .min()
    }

    pub fn push(&mut self, entry: TranscriptEntry) {
        self.version = self.version.saturating_add(1);
        let changed_index = self.entries.len();
        self.entries.push(entry);
        self.entry_versions.push(self.version);
        self.changes.push(TranscriptChange {
            version: self.version,
            index: changed_index,
        });
    }

    pub fn append_assistant_text(&mut self, text: &str) {
        match self.entries.last_mut() {
            Some(TranscriptEntry::Assistant { text: existing }) => {
                existing.push_str(text);
                self.bump_last_entry_version();
            }
            _ => self.push(TranscriptEntry::Assistant {
                text: text.to_owned(),
            }),
        }
    }

    pub fn append_thinking_text(&mut self, text: &str) {
        match self.entries.last_mut() {
            Some(TranscriptEntry::Thinking { text: existing }) => {
                existing.push_str(text);
                self.bump_last_entry_version();
            }
            _ => self.push(TranscriptEntry::Thinking {
                text: text.to_owned(),
            }),
        }
    }

    fn bump_last_entry_version(&mut self) {
        self.version = self.version.saturating_add(1);
        if let Some(version) = self.entry_versions.last_mut() {
            *version = self.version;
            self.record_change(self.entries.len().saturating_sub(1));
        }
    }

    fn record_change(&mut self, index: usize) {
        if let Some(change) = self.changes.last_mut()
            && change.index == index
        {
            change.version = self.version;
            return;
        }

        self.changes.push(TranscriptChange {
            version: self.version,
            index,
        });
    }

    fn push_message(&mut self, message: &AiMessage) {
        match message {
            AiMessage::User(message) => {
                if let Some(text) = user_content_text(&message.content) {
                    self.push(TranscriptEntry::User { text });
                }
            }
            AiMessage::Assistant(message) => {
                for part in &message.content {
                    self.push_assistant_content_part(part);
                }
            }
            AiMessage::ToolResult(message) => {
                if let Some(text) = tool_result_text(&message.content) {
                    self.push(TranscriptEntry::ToolResult {
                        id: message.tool_call_id.clone(),
                        text,
                    });
                }
            }
        }
    }

    fn push_assistant_content_part(&mut self, part: &AssistantContentPart) {
        match part {
            AssistantContentPart::Text { text, .. } => self.append_assistant_text(text),
            AssistantContentPart::Thinking { thinking, .. } => self.append_thinking_text(thinking),
            AssistantContentPart::ToolCall(call) => self.push(TranscriptEntry::ToolCall {
                id: call.id.clone(),
                name: call.name.clone(),
            }),
        }
    }
}

fn user_content_text(content: &UserContent) -> Option<String> {
    match content {
        UserContent::Text(text) => Some(text.clone()),
        UserContent::Parts(parts) => {
            join_non_empty_text(parts.iter().filter_map(|part| match part {
                UserContentPart::Text { text, .. } => Some(text.as_str()),
                UserContentPart::Image { .. } => None,
            }))
        }
    }
}

fn tool_result_text(content: &[ToolResultContentPart]) -> Option<String> {
    join_non_empty_text(content.iter().filter_map(|part| match part {
        ToolResultContentPart::Text { text, .. } => Some(text.as_str()),
        ToolResultContentPart::Image { .. } => None,
    }))
}

fn join_non_empty_text<'text>(parts: impl Iterator<Item = &'text str>) -> Option<String> {
    let text = parts.collect::<Vec<_>>().join("\n");

    if text.is_empty() { None } else { Some(text) }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
struct TranscriptChange {
    version: u64,
    index: usize,
}

#[derive(Debug, Clone, Eq, PartialEq)]
pub enum TranscriptEntry {
    User { text: String },
    Assistant { text: String },
    Thinking { text: String },
    ToolCall { id: String, name: String },
    ToolResult { id: String, text: String },
    Error { message: String },
}

#[cfg(test)]
mod tests {
    use super::{Transcript, TranscriptEntry};

    #[test]
    fn repeated_assistant_deltas_coalesce_change_metadata() {
        let mut transcript = Transcript::default();
        transcript.push(TranscriptEntry::User {
            text: "hello".to_owned(),
        });
        transcript.append_assistant_text("a");
        let change_count = transcript.changes.len();

        for _ in 0..1_000 {
            transcript.append_assistant_text("b");
        }

        assert_eq!(transcript.entries.len(), 2);
        assert_eq!(transcript.changes.len(), change_count);
    }
}
