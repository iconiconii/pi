#![forbid(unsafe_code)]

use std::{
    cell::{Ref, RefCell},
    fmt,
};

use pi_ai_types::{content::AssistantContentPart, runtime::RuntimeEvent};

use crate::{
    input::InputBuffer,
    keymap::TuiAction,
    selector::SelectorState,
    transcript::{Transcript, TranscriptEntry},
    viewport::{TranscriptRenderCache, TranscriptViewport},
};

const SELECTOR_ACTION_VISIBLE_HEIGHT: usize = 10;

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
    OpenSessionSelector,
    OpenModelSelector,
    ConfirmSelector { kind: SelectorKind, value: String },
    CancelSelector { kind: SelectorKind },
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum SelectorKind {
    Session,
    Model,
}

#[derive(Debug, Clone, Eq, PartialEq)]
pub struct SelectorItem {
    value: String,
    label: String,
}

impl SelectorItem {
    #[must_use]
    pub fn new(value: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
        }
    }

    #[must_use]
    pub fn value(&self) -> &str {
        &self.value
    }

    #[must_use]
    pub fn label(&self) -> &str {
        &self.label
    }
}

impl From<String> for SelectorItem {
    fn from(value: String) -> Self {
        Self {
            label: value.clone(),
            value,
        }
    }
}

impl From<&str> for SelectorItem {
    fn from(value: &str) -> Self {
        Self::from(value.to_owned())
    }
}

#[derive(Debug, Clone, Eq, PartialEq)]
pub struct SelectorOverlay {
    kind: SelectorKind,
    state: SelectorState<SelectorItem>,
}

impl SelectorOverlay {
    #[must_use]
    pub const fn kind(&self) -> SelectorKind {
        self.kind
    }

    #[must_use]
    pub const fn title(&self) -> &'static str {
        match self.kind {
            SelectorKind::Session => "Session Selector",
            SelectorKind::Model => "Model Selector",
        }
    }

    #[must_use]
    pub const fn state(&self) -> &SelectorState<SelectorItem> {
        &self.state
    }
}

pub struct TuiApp {
    input: InputBuffer,
    transcript: Transcript,
    viewport: RefCell<TranscriptViewport>,
    render_cache: RefCell<TranscriptRenderCache>,
    state: PromptState,
    provider_id: String,
    model_id: String,
    selector_overlay: Option<SelectorOverlay>,
}

impl fmt::Debug for TuiApp {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("TuiApp")
            .field("input", &self.input)
            .field("transcript", &self.transcript)
            .field("viewport", &self.viewport.borrow())
            .field("render_cache", &self.render_cache.borrow())
            .field("state", &self.state)
            .field("provider_id", &self.provider_id)
            .field("model_id", &self.model_id)
            .field("selector_overlay", &self.selector_overlay)
            .finish()
    }
}

impl Clone for TuiApp {
    fn clone(&self) -> Self {
        Self {
            input: self.input.clone(),
            transcript: self.transcript.clone(),
            viewport: RefCell::new(self.viewport.borrow().clone()),
            render_cache: RefCell::new(self.render_cache.borrow().clone()),
            state: self.state,
            provider_id: self.provider_id.clone(),
            model_id: self.model_id.clone(),
            selector_overlay: self.selector_overlay.clone(),
        }
    }
}

impl PartialEq for TuiApp {
    fn eq(&self, other: &Self) -> bool {
        self.input == other.input
            && self.transcript == other.transcript
            && *self.viewport.borrow() == *other.viewport.borrow()
            && self.state == other.state
            && self.provider_id == other.provider_id
            && self.model_id == other.model_id
            && self.selector_overlay == other.selector_overlay
    }
}

impl Eq for TuiApp {}

impl TuiApp {
    #[must_use]
    pub fn new(provider_id: impl Into<String>, model_id: impl Into<String>) -> Self {
        Self {
            input: InputBuffer::new(),
            transcript: Transcript::default(),
            viewport: RefCell::new(TranscriptViewport::default()),
            render_cache: RefCell::new(TranscriptRenderCache::default()),
            state: PromptState::Idle,
            provider_id: provider_id.into(),
            model_id: model_id.into(),
            selector_overlay: None,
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
    pub fn transcript_viewport(&self) -> Ref<'_, TranscriptViewport> {
        self.viewport.borrow()
    }

    #[must_use]
    pub(crate) fn visible_transcript_rows(&self, width: u16, height: u16) -> Vec<String> {
        self.render_cache.borrow_mut().visible_rows(
            &self.transcript,
            &mut self.viewport.borrow_mut(),
            width,
            height,
        )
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

    #[must_use]
    pub const fn selector_overlay(&self) -> Option<&SelectorOverlay> {
        self.selector_overlay.as_ref()
    }

    pub fn open_session_selector<I>(&mut self, rows: I)
    where
        I: IntoIterator,
        I::Item: Into<SelectorItem>,
    {
        self.open_selector(SelectorKind::Session, rows);
    }

    pub fn open_model_selector<I>(&mut self, rows: I)
    where
        I: IntoIterator,
        I::Item: Into<SelectorItem>,
    {
        self.open_selector(SelectorKind::Model, rows);
    }

    pub fn push_selector_query_char(&mut self, character: char) {
        if let Some(overlay) = &mut self.selector_overlay {
            overlay
                .state
                .push_query_char(character, SelectorItem::label);
        }
    }

    pub fn apply_action(&mut self, action: TuiAction) -> Option<AppCommand> {
        if matches!(
            action,
            TuiAction::SelectorMoveUp
                | TuiAction::SelectorMoveDown
                | TuiAction::SelectorPageUp
                | TuiAction::SelectorPageDown
                | TuiAction::SelectorHome
                | TuiAction::SelectorEnd
                | TuiAction::SelectorConfirm
                | TuiAction::SelectorCancel
                | TuiAction::SelectorDeleteBackward
        ) {
            return self.apply_selector_action(action);
        }

        match action {
            TuiAction::OpenSessionSelector => Some(AppCommand::OpenSessionSelector),
            TuiAction::OpenModelSelector => Some(AppCommand::OpenModelSelector),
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
            TuiAction::ScrollTranscriptPageUp => {
                self.viewport.borrow_mut().scroll_up(10);
                None
            }
            TuiAction::ScrollTranscriptPageDown => {
                self.viewport.borrow_mut().scroll_down(10);
                None
            }
            TuiAction::ScrollTranscriptToTop => {
                self.viewport.borrow_mut().scroll_to_top();
                None
            }
            TuiAction::ScrollTranscriptToBottom => {
                self.viewport.borrow_mut().scroll_to_bottom();
                None
            }
            TuiAction::SelectorMoveUp
            | TuiAction::SelectorMoveDown
            | TuiAction::SelectorPageUp
            | TuiAction::SelectorPageDown
            | TuiAction::SelectorHome
            | TuiAction::SelectorEnd
            | TuiAction::SelectorConfirm
            | TuiAction::SelectorCancel
            | TuiAction::SelectorDeleteBackward => unreachable!("selector actions return above"),
        }
    }

    fn apply_selector_action(&mut self, action: TuiAction) -> Option<AppCommand> {
        match action {
            TuiAction::SelectorMoveUp => {
                self.with_selector_state(|selector| {
                    selector.move_up(SELECTOR_ACTION_VISIBLE_HEIGHT);
                });
                None
            }
            TuiAction::SelectorMoveDown => {
                self.with_selector_state(|selector| {
                    selector.move_down(SELECTOR_ACTION_VISIBLE_HEIGHT);
                });
                None
            }
            TuiAction::SelectorPageUp => {
                self.with_selector_state(|selector| {
                    selector.move_page_up(SELECTOR_ACTION_VISIBLE_HEIGHT);
                });
                None
            }
            TuiAction::SelectorPageDown => {
                self.with_selector_state(|selector| {
                    selector.move_page_down(SELECTOR_ACTION_VISIBLE_HEIGHT);
                });
                None
            }
            TuiAction::SelectorHome => {
                self.with_selector_state(|selector| {
                    selector.move_home(SELECTOR_ACTION_VISIBLE_HEIGHT);
                });
                None
            }
            TuiAction::SelectorEnd => {
                self.with_selector_state(|selector| {
                    selector.move_end(SELECTOR_ACTION_VISIBLE_HEIGHT);
                });
                None
            }
            TuiAction::SelectorConfirm => self.confirm_selector(),
            TuiAction::SelectorCancel => self.cancel_selector(),
            TuiAction::SelectorDeleteBackward => {
                self.with_selector_state(|selector| {
                    selector.delete_query_backward(SelectorItem::label);
                });
                None
            }
            TuiAction::OpenSessionSelector
            | TuiAction::OpenModelSelector
            | TuiAction::SubmitPrompt
            | TuiAction::InsertNewline
            | TuiAction::AbortPrompt
            | TuiAction::Quit
            | TuiAction::ClearInput
            | TuiAction::DeleteBackward
            | TuiAction::MoveCursorLeft
            | TuiAction::MoveCursorRight
            | TuiAction::MoveCursorStart
            | TuiAction::MoveCursorEnd
            | TuiAction::ScrollTranscriptPageUp
            | TuiAction::ScrollTranscriptPageDown
            | TuiAction::ScrollTranscriptToTop
            | TuiAction::ScrollTranscriptToBottom => {
                unreachable!("non-selector actions handled by apply_action")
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

    pub fn selected_selector_command(&self) -> Option<AppCommand> {
        let overlay = self.selector_overlay.as_ref()?;
        let selected_index = overlay.state.selected_backing_index()?;
        let value = overlay
            .state
            .items()
            .get(selected_index)?
            .value()
            .to_owned();
        Some(AppCommand::ConfirmSelector {
            kind: overlay.kind,
            value,
        })
    }

    pub fn close_selector(&mut self) -> Option<SelectorKind> {
        self.selector_overlay.take().map(|overlay| overlay.kind)
    }

    pub fn set_model(&mut self, provider_id: impl Into<String>, model_id: impl Into<String>) {
        self.provider_id = provider_id.into();
        self.model_id = model_id.into();
    }

    pub fn replace_transcript(&mut self, transcript: Transcript) {
        self.transcript = transcript;
        *self.viewport.borrow_mut() = TranscriptViewport::default();
        *self.render_cache.borrow_mut() = TranscriptRenderCache::default();
    }

    fn open_selector<I>(&mut self, kind: SelectorKind, rows: I)
    where
        I: IntoIterator,
        I::Item: Into<SelectorItem>,
    {
        self.selector_overlay = Some(SelectorOverlay {
            kind,
            state: SelectorState::new(rows.into_iter().map(Into::into).collect()),
        });
    }

    fn with_selector_state(&mut self, apply: impl FnOnce(&mut SelectorState<SelectorItem>)) {
        if let Some(overlay) = &mut self.selector_overlay {
            apply(&mut overlay.state);
        }
    }

    fn confirm_selector(&mut self) -> Option<AppCommand> {
        let command = self.selected_selector_command();
        let _ = self.close_selector();
        command
    }

    fn cancel_selector(&mut self) -> Option<AppCommand> {
        let overlay = self.selector_overlay.take()?;
        Some(AppCommand::CancelSelector { kind: overlay.kind })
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
