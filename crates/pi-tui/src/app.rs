#![forbid(unsafe_code)]

use pi_ai_types::{content::AssistantContentPart, runtime::RuntimeEvent};

use crate::{
    input::InputBuffer,
    keymap::TuiAction,
    transcript::{Transcript, TranscriptEntry},
};

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum PromptState {
    Idle,
    Running,
    Aborting,
    Error,
    Exiting,
}

#[derive(Debug, Clone, Eq, PartialEq)]
pub enum AppCommand {
    SubmitPrompt { prompt: String },
    AbortPrompt,
    Quit,
}

#[derive(Debug, Clone, Eq, PartialEq)]
pub struct TuiApp {
    input: InputBuffer,
    transcript: Transcript,
    state: PromptState,
    provider_id: String,
    model_id: String,
}

impl TuiApp {
    #[must_use]
    pub fn new(provider_id: impl Into<String>, model_id: impl Into<String>) -> Self {
        Self {
            input: InputBuffer::new(),
            transcript: Transcript::default(),
            state: PromptState::Idle,
            provider_id: provider_id.into(),
            model_id: model_id.into(),
        }
    }

    #[must_use]
    pub const fn input(&self) -> &InputBuffer {
        &self.input
    }

    pub fn input_mut(&mut self) -> &mut InputBuffer {
        &mut self.input
    }

    #[must_use]
    pub const fn transcript(&self) -> &Transcript {
        &self.transcript
    }

    #[must_use]
    pub const fn state(&self) -> PromptState {
        self.state
    }

    #[must_use]
    pub fn provider_id(&self) -> &str {
        &self.provider_id
    }

    #[must_use]
    pub fn model_id(&self) -> &str {
        &self.model_id
    }

    pub fn apply_action(&mut self, action: TuiAction) -> Option<AppCommand> {
        match action {
            TuiAction::SubmitPrompt => self.submit_prompt(),
            TuiAction::InsertNewline => {
                self.input.insert_newline();
                None
            }
            TuiAction::AbortPrompt if self.state == PromptState::Running => {
                self.state = PromptState::Aborting;
                Some(AppCommand::AbortPrompt)
            }
            TuiAction::AbortPrompt => None,
            TuiAction::Quit => {
                self.state = PromptState::Exiting;
                Some(AppCommand::Quit)
            }
            TuiAction::ClearInput => {
                self.input.clear();
                None
            }
            TuiAction::DeleteBackward => {
                self.input.delete_backward();
                None
            }
            TuiAction::MoveCursorLeft => {
                self.input.move_left();
                None
            }
            TuiAction::MoveCursorRight => {
                self.input.move_right();
                None
            }
            TuiAction::MoveCursorStart => {
                self.input.move_start();
                None
            }
            TuiAction::MoveCursorEnd => {
                self.input.move_end();
                None
            }
        }
    }

    pub fn begin_prompt(&mut self, prompt: String) {
        self.transcript.push(TranscriptEntry::User { text: prompt });
        self.state = PromptState::Running;
    }

    pub fn apply_runtime_event(&mut self, event: RuntimeEvent) {
        match event {
            RuntimeEvent::AssistantText { text } => self.transcript.append_assistant_text(&text),
            RuntimeEvent::AssistantThinking { text } => self.transcript.append_thinking_text(&text),
            RuntimeEvent::AssistantContent { content } => {
                for part in content {
                    self.apply_assistant_content_part(part);
                }
            }
            RuntimeEvent::ToolCall { call } => self.transcript.push(TranscriptEntry::ToolCall {
                id: call.id,
                name: call.name,
            }),
            RuntimeEvent::ToolResult { result } => {
                self.transcript.push(TranscriptEntry::ToolResult {
                    id: result.call_id,
                    text: result.content,
                });
            }
            RuntimeEvent::Stop { .. } => self.complete_prompt(),
        }
    }

    pub fn complete_prompt(&mut self) {
        self.state = PromptState::Idle;
    }

    pub fn fail_prompt(&mut self, message: impl Into<String>) {
        self.transcript.push(TranscriptEntry::Error {
            message: message.into(),
        });
        self.state = PromptState::Error;
    }

    fn submit_prompt(&mut self) -> Option<AppCommand> {
        if !matches!(self.state, PromptState::Idle | PromptState::Error)
            || self.input.text().is_empty()
        {
            return None;
        }

        let prompt = self.input.text().to_owned();
        self.input.clear();
        self.begin_prompt(prompt.clone());

        Some(AppCommand::SubmitPrompt { prompt })
    }

    fn apply_assistant_content_part(&mut self, part: AssistantContentPart) {
        match part {
            AssistantContentPart::Text { text, .. } => self.transcript.append_assistant_text(&text),
            AssistantContentPart::Thinking { thinking, .. } => {
                self.transcript.append_thinking_text(&thinking);
            }
            AssistantContentPart::ToolCall(call) => {
                self.transcript.push(TranscriptEntry::ToolCall {
                    id: call.id,
                    name: call.name,
                });
            }
        }
    }
}
