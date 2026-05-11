#![forbid(unsafe_code)]

#[derive(Debug, Default, Clone, Eq, PartialEq)]
pub struct Transcript {
    entries: Vec<TranscriptEntry>,
}

impl Transcript {
    #[must_use]
    pub fn entries(&self) -> &[TranscriptEntry] {
        &self.entries
    }

    pub fn push(&mut self, entry: TranscriptEntry) {
        self.entries.push(entry);
    }

    pub fn append_assistant_text(&mut self, text: &str) {
        match self.entries.last_mut() {
            Some(TranscriptEntry::Assistant { text: existing }) => existing.push_str(text),
            _ => self.push(TranscriptEntry::Assistant {
                text: text.to_owned(),
            }),
        }
    }

    pub fn append_thinking_text(&mut self, text: &str) {
        match self.entries.last_mut() {
            Some(TranscriptEntry::Thinking { text: existing }) => existing.push_str(text),
            _ => self.push(TranscriptEntry::Thinking {
                text: text.to_owned(),
            }),
        }
    }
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
