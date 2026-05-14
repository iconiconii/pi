#![forbid(unsafe_code)]

use std::{
    cell::{Ref, RefCell},
    fmt,
};

use pi_ai_types::{content::AssistantContentPart, runtime::RuntimeEvent};
use pi_app_core::SessionTreeMode;

use crate::{
    auth_setup::{AuthProviderRow, AuthSetupOverlay, SecretInput},
    input::InputBuffer,
    keymap::TuiAction,
    selector::SelectorState,
    transcript::{Transcript, TranscriptEntry},
    tree_view::TreeSelectorRow,
    viewport::{TranscriptRenderCache, TranscriptViewport},
};

const SELECTOR_ACTION_VISIBLE_HEIGHT: usize = 10;

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum PromptState {
    Idle,
    Running,
    Aborting,
    Compacting,
    CompactionComplete,
    CompactionError,
    Error,
    Exiting,
}

#[derive(Clone, Eq, PartialEq)]
pub enum AppCommand {
    OpenLogin,
    OpenLogout,
    SubmitPrompt {
        prompt: String,
    },
    AbortPrompt,
    Quit,
    OpenSessionSelector,
    OpenModelSelector,
    OpenTree,
    OpenForkTree,
    SwitchTreeEntry {
        entry_id: String,
    },
    ForkFromTreeEntry {
        entry_id: String,
    },
    StartNewSession,
    NameSession {
        name: String,
    },
    OpenResumeSelector,
    ConfirmSelector {
        kind: SelectorKind,
        value: String,
    },
    CancelSelector {
        kind: SelectorKind,
    },
    CancelTreeSelector {
        mode: SessionTreeMode,
    },
    ConfirmLoginProvider {
        provider_id: String,
    },
    SubmitApiKey {
        provider_id: String,
        api_key: String,
    },
    ConfirmLogoutProvider {
        provider_id: String,
    },
    CancelAuthSetup,
}

impl fmt::Debug for AppCommand {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OpenLogin => formatter.write_str("OpenLogin"),
            Self::OpenLogout => formatter.write_str("OpenLogout"),
            Self::SubmitPrompt { prompt } => formatter
                .debug_struct("SubmitPrompt")
                .field("prompt", prompt)
                .finish(),
            Self::AbortPrompt => formatter.write_str("AbortPrompt"),
            Self::Quit => formatter.write_str("Quit"),
            Self::OpenSessionSelector => formatter.write_str("OpenSessionSelector"),
            Self::OpenModelSelector => formatter.write_str("OpenModelSelector"),
            Self::OpenTree => formatter.write_str("OpenTree"),
            Self::OpenForkTree => formatter.write_str("OpenForkTree"),
            Self::SwitchTreeEntry { entry_id } => formatter
                .debug_struct("SwitchTreeEntry")
                .field("entry_id", entry_id)
                .finish(),
            Self::ForkFromTreeEntry { entry_id } => formatter
                .debug_struct("ForkFromTreeEntry")
                .field("entry_id", entry_id)
                .finish(),
            Self::StartNewSession => formatter.write_str("StartNewSession"),
            Self::NameSession { name } => formatter
                .debug_struct("NameSession")
                .field("name", name)
                .finish(),
            Self::OpenResumeSelector => formatter.write_str("OpenResumeSelector"),
            Self::ConfirmSelector { kind, value } => formatter
                .debug_struct("ConfirmSelector")
                .field("kind", kind)
                .field("value", value)
                .finish(),
            Self::CancelSelector { kind } => formatter
                .debug_struct("CancelSelector")
                .field("kind", kind)
                .finish(),
            Self::CancelTreeSelector { mode } => formatter
                .debug_struct("CancelTreeSelector")
                .field("mode", mode)
                .finish(),
            Self::ConfirmLoginProvider { provider_id } => formatter
                .debug_struct("ConfirmLoginProvider")
                .field("provider_id", provider_id)
                .finish(),
            Self::SubmitApiKey {
                provider_id,
                api_key: _,
            } => formatter
                .debug_struct("SubmitApiKey")
                .field("provider_id", provider_id)
                .field("api_key", &"<redacted>")
                .finish(),
            Self::ConfirmLogoutProvider { provider_id } => formatter
                .debug_struct("ConfirmLogoutProvider")
                .field("provider_id", provider_id)
                .finish(),
            Self::CancelAuthSetup => formatter.write_str("CancelAuthSetup"),
        }
    }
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

#[derive(Debug, Clone, Eq, PartialEq)]
pub struct TreeSelectorOverlay {
    mode: SessionTreeMode,
    state: SelectorState<TreeSelectorRow>,
}

impl TreeSelectorOverlay {
    #[must_use]
    pub const fn mode(&self) -> SessionTreeMode {
        self.mode
    }

    #[must_use]
    pub const fn title(&self) -> &'static str {
        match self.mode {
            SessionTreeMode::Switch => "Session Tree",
            SessionTreeMode::Fork => "Fork From Tree",
        }
    }

    #[must_use]
    pub const fn state(&self) -> &SelectorState<TreeSelectorRow> {
        &self.state
    }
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
    tree_selector_overlay: Option<TreeSelectorOverlay>,
    auth_setup_overlay: Option<AuthSetupOverlay>,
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
            .field("tree_selector_overlay", &self.tree_selector_overlay)
            .field("auth_setup_overlay", &self.auth_setup_overlay)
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
            tree_selector_overlay: self.tree_selector_overlay.clone(),
            auth_setup_overlay: self.auth_setup_overlay.clone(),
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
            && self.tree_selector_overlay == other.tree_selector_overlay
            && self.auth_setup_overlay == other.auth_setup_overlay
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
            tree_selector_overlay: None,
            auth_setup_overlay: None,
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

    #[must_use]
    pub const fn tree_selector_overlay(&self) -> Option<&TreeSelectorOverlay> {
        self.tree_selector_overlay.as_ref()
    }

    #[must_use]
    pub const fn auth_setup_overlay(&self) -> Option<&AuthSetupOverlay> {
        self.auth_setup_overlay.as_ref()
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

    pub fn open_tree_selector<I>(&mut self, mode: SessionTreeMode, rows: I)
    where
        I: IntoIterator,
        I::Item: Into<TreeSelectorRow>,
    {
        self.selector_overlay = None;
        self.auth_setup_overlay = None;
        self.tree_selector_overlay = Some(TreeSelectorOverlay {
            mode,
            state: SelectorState::new(rows.into_iter().map(Into::into).collect()),
        });
    }

    pub fn open_login_selector<I>(&mut self, rows: I)
    where
        I: IntoIterator,
        I::Item: Into<AuthProviderRow>,
    {
        self.selector_overlay = None;
        self.auth_setup_overlay = Some(AuthSetupOverlay::ProviderSelector(SelectorState::new(
            rows.into_iter().map(Into::into).collect(),
        )));
    }

    pub fn open_logout_selector<I>(&mut self, rows: I)
    where
        I: IntoIterator,
        I::Item: Into<AuthProviderRow>,
    {
        self.selector_overlay = None;
        self.auth_setup_overlay = Some(AuthSetupOverlay::LogoutSelector(SelectorState::new(
            rows.into_iter().map(Into::into).collect(),
        )));
    }

    pub fn open_api_key_entry(
        &mut self,
        provider_id: impl Into<String>,
        provider_name: impl Into<String>,
    ) {
        self.selector_overlay = None;
        self.auth_setup_overlay = Some(AuthSetupOverlay::ApiKeyEntry {
            provider_id: provider_id.into(),
            provider_name: provider_name.into(),
            secret_input: SecretInput::default(),
        });
    }

    pub fn push_auth_secret_char(&mut self, character: char) {
        if let Some(secret_input) = self
            .auth_setup_overlay
            .as_mut()
            .and_then(AuthSetupOverlay::secret_input_mut)
        {
            secret_input.push_char(character);
        }
    }

    pub fn push_selector_query_char(&mut self, character: char) {
        if let Some(selector) = self
            .auth_setup_overlay
            .as_mut()
            .and_then(AuthSetupOverlay::selector_state_mut)
        {
            selector.push_query_char(character, AuthProviderRow::label);
            return;
        }

        if let Some(overlay) = &mut self.selector_overlay {
            overlay
                .state
                .push_query_char(character, SelectorItem::label);
            return;
        }

        if let Some(overlay) = &mut self.tree_selector_overlay {
            overlay
                .state
                .push_query_char(character, TreeSelectorRow::label);
        }
    }

    #[must_use]
    pub fn selected_auth_provider_id(&self) -> Option<String> {
        let overlay = self.auth_setup_overlay.as_ref()?;
        let state = overlay.selector_state()?;
        let selected_index = state.selected_backing_index()?;
        Some(state.items().get(selected_index)?.provider_id().to_owned())
    }

    pub fn close_auth_setup(&mut self) {
        self.auth_setup_overlay = None;
    }

    pub fn apply_action(&mut self, action: TuiAction) -> Option<AppCommand> {
        if matches!(
            action,
            TuiAction::AuthSubmit | TuiAction::AuthCancel | TuiAction::AuthDeleteBackward
        ) {
            return self.apply_auth_entry_action(action);
        }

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
            if self.auth_setup_overlay.is_some() {
                return self.apply_auth_selector_action(action);
            }

            if self.tree_selector_overlay.is_some() {
                return self.apply_tree_selector_action(action);
            }

            return self.apply_selector_action(action);
        }

        match action {
            TuiAction::OpenLogin => Some(AppCommand::OpenLogin),
            TuiAction::OpenLogout => Some(AppCommand::OpenLogout),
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
            TuiAction::AuthSubmit | TuiAction::AuthCancel | TuiAction::AuthDeleteBackward => {
                unreachable!("auth entry actions return above")
            }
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
            TuiAction::OpenLogin
            | TuiAction::OpenLogout
            | TuiAction::OpenSessionSelector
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
            | TuiAction::ScrollTranscriptToBottom
            | TuiAction::AuthSubmit
            | TuiAction::AuthCancel
            | TuiAction::AuthDeleteBackward => {
                unreachable!("non-selector actions handled by apply_action")
            }
        }
    }

    fn apply_auth_selector_action(&mut self, action: TuiAction) -> Option<AppCommand> {
        match action {
            TuiAction::SelectorMoveUp => {
                self.with_auth_selector_state(|selector| {
                    selector.move_up(SELECTOR_ACTION_VISIBLE_HEIGHT);
                });
                None
            }
            TuiAction::SelectorMoveDown => {
                self.with_auth_selector_state(|selector| {
                    selector.move_down(SELECTOR_ACTION_VISIBLE_HEIGHT);
                });
                None
            }
            TuiAction::SelectorPageUp => {
                self.with_auth_selector_state(|selector| {
                    selector.move_page_up(SELECTOR_ACTION_VISIBLE_HEIGHT);
                });
                None
            }
            TuiAction::SelectorPageDown => {
                self.with_auth_selector_state(|selector| {
                    selector.move_page_down(SELECTOR_ACTION_VISIBLE_HEIGHT);
                });
                None
            }
            TuiAction::SelectorHome => {
                self.with_auth_selector_state(|selector| {
                    selector.move_home(SELECTOR_ACTION_VISIBLE_HEIGHT);
                });
                None
            }
            TuiAction::SelectorEnd => {
                self.with_auth_selector_state(|selector| {
                    selector.move_end(SELECTOR_ACTION_VISIBLE_HEIGHT);
                });
                None
            }
            TuiAction::SelectorConfirm => self.confirm_auth_selector(),
            TuiAction::SelectorCancel => self.cancel_auth_setup(),
            TuiAction::SelectorDeleteBackward => {
                self.with_auth_selector_state(|selector| {
                    selector.delete_query_backward(AuthProviderRow::label);
                });
                None
            }
            TuiAction::OpenLogin
            | TuiAction::OpenLogout
            | TuiAction::OpenSessionSelector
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
            | TuiAction::ScrollTranscriptToBottom
            | TuiAction::AuthSubmit
            | TuiAction::AuthCancel
            | TuiAction::AuthDeleteBackward => {
                unreachable!("non-selector actions handled by apply_action")
            }
        }
    }

    fn apply_tree_selector_action(&mut self, action: TuiAction) -> Option<AppCommand> {
        match action {
            TuiAction::SelectorMoveUp => {
                self.with_tree_selector_state(|selector| {
                    selector.move_up(SELECTOR_ACTION_VISIBLE_HEIGHT);
                });
                None
            }
            TuiAction::SelectorMoveDown => {
                self.with_tree_selector_state(|selector| {
                    selector.move_down(SELECTOR_ACTION_VISIBLE_HEIGHT);
                });
                None
            }
            TuiAction::SelectorPageUp => {
                self.with_tree_selector_state(|selector| {
                    selector.move_page_up(SELECTOR_ACTION_VISIBLE_HEIGHT);
                });
                None
            }
            TuiAction::SelectorPageDown => {
                self.with_tree_selector_state(|selector| {
                    selector.move_page_down(SELECTOR_ACTION_VISIBLE_HEIGHT);
                });
                None
            }
            TuiAction::SelectorHome => {
                self.with_tree_selector_state(|selector| {
                    selector.move_home(SELECTOR_ACTION_VISIBLE_HEIGHT);
                });
                None
            }
            TuiAction::SelectorEnd => {
                self.with_tree_selector_state(|selector| {
                    selector.move_end(SELECTOR_ACTION_VISIBLE_HEIGHT);
                });
                None
            }
            TuiAction::SelectorConfirm => self.confirm_tree_selector(),
            TuiAction::SelectorCancel => self.cancel_tree_selector(),
            TuiAction::SelectorDeleteBackward => {
                self.with_tree_selector_state(|selector| {
                    selector.delete_query_backward(TreeSelectorRow::label);
                });
                None
            }
            TuiAction::OpenLogin
            | TuiAction::OpenLogout
            | TuiAction::OpenSessionSelector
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
            | TuiAction::ScrollTranscriptToBottom
            | TuiAction::AuthSubmit
            | TuiAction::AuthCancel
            | TuiAction::AuthDeleteBackward => {
                unreachable!("non-selector actions handled by apply_action")
            }
        }
    }

    fn apply_auth_entry_action(&mut self, action: TuiAction) -> Option<AppCommand> {
        match action {
            TuiAction::AuthSubmit => self.submit_auth_entry(),
            TuiAction::AuthCancel => self.cancel_auth_setup(),
            TuiAction::AuthDeleteBackward => {
                if let Some(secret_input) = self
                    .auth_setup_overlay
                    .as_mut()
                    .and_then(AuthSetupOverlay::secret_input_mut)
                {
                    secret_input.delete_backward();
                }
                None
            }
            TuiAction::OpenLogin
            | TuiAction::OpenLogout
            | TuiAction::OpenSessionSelector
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
            | TuiAction::ScrollTranscriptToBottom
            | TuiAction::SelectorMoveUp
            | TuiAction::SelectorMoveDown
            | TuiAction::SelectorPageUp
            | TuiAction::SelectorPageDown
            | TuiAction::SelectorHome
            | TuiAction::SelectorEnd
            | TuiAction::SelectorConfirm
            | TuiAction::SelectorCancel
            | TuiAction::SelectorDeleteBackward => {
                unreachable!("non-auth entry actions handled by apply_action")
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

    pub fn begin_compaction(&mut self) {
        self.state = PromptState::Compacting;
    }

    pub fn complete_compaction(&mut self) {
        self.state = PromptState::CompactionComplete;
    }

    pub fn fail_compaction(&mut self, message: impl Into<String>) {
        self.transcript.push(TranscriptEntry::Error {
            message: message.into(),
        });
        self.state = PromptState::CompactionError;
    }

    pub fn fail_prompt(&mut self, message: impl Into<String>) {
        self.transcript.push(TranscriptEntry::Error {
            message: message.into(),
        });
        self.state = PromptState::Error;
    }

    fn submit_prompt(&mut self) -> Option<AppCommand> {
        if !matches!(
            self.state,
            PromptState::Idle
                | PromptState::Error
                | PromptState::CompactionComplete
                | PromptState::CompactionError
        ) || self.input.text().is_empty()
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

    pub fn close_tree_selector(&mut self) -> Option<SessionTreeMode> {
        self.tree_selector_overlay
            .take()
            .map(|overlay| overlay.mode)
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
        self.tree_selector_overlay = None;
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

    fn with_auth_selector_state(
        &mut self,
        apply: impl FnOnce(&mut SelectorState<AuthProviderRow>),
    ) {
        if let Some(selector) = self
            .auth_setup_overlay
            .as_mut()
            .and_then(AuthSetupOverlay::selector_state_mut)
        {
            apply(selector);
        }
    }

    fn with_tree_selector_state(
        &mut self,
        apply: impl FnOnce(&mut SelectorState<TreeSelectorRow>),
    ) {
        if let Some(overlay) = &mut self.tree_selector_overlay {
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

    fn confirm_tree_selector(&mut self) -> Option<AppCommand> {
        let overlay = self.tree_selector_overlay.as_ref()?;
        let selected_index = overlay.state.selected_backing_index()?;
        let entry_id = overlay
            .state
            .items()
            .get(selected_index)?
            .entry_id()
            .to_owned();
        let mode = overlay.mode;
        self.tree_selector_overlay = None;

        match mode {
            SessionTreeMode::Switch => Some(AppCommand::SwitchTreeEntry { entry_id }),
            SessionTreeMode::Fork => Some(AppCommand::ForkFromTreeEntry { entry_id }),
        }
    }

    fn cancel_tree_selector(&mut self) -> Option<AppCommand> {
        let overlay = self.tree_selector_overlay.take()?;
        Some(AppCommand::CancelTreeSelector { mode: overlay.mode })
    }

    fn confirm_auth_selector(&mut self) -> Option<AppCommand> {
        let overlay = self.auth_setup_overlay.as_ref()?;
        match overlay {
            AuthSetupOverlay::ProviderSelector(state) => {
                let selected_index = state.selected_backing_index()?;
                let provider_id = state.items().get(selected_index)?.provider_id().to_owned();
                Some(AppCommand::ConfirmLoginProvider { provider_id })
            }
            AuthSetupOverlay::LogoutSelector(state) => {
                let selected_index = state.selected_backing_index()?;
                let provider_id = state.items().get(selected_index)?.provider_id().to_owned();
                Some(AppCommand::ConfirmLogoutProvider { provider_id })
            }
            AuthSetupOverlay::ApiKeyEntry { .. } => None,
        }
    }

    fn submit_auth_entry(&mut self) -> Option<AppCommand> {
        let overlay = self.auth_setup_overlay.as_ref()?;
        match overlay {
            AuthSetupOverlay::ApiKeyEntry {
                provider_id,
                secret_input,
                ..
            } => {
                let api_key = if let Ok(value) = secret_input.validated_value() {
                    value.to_owned()
                } else {
                    return None;
                };
                Some(AppCommand::SubmitApiKey {
                    provider_id: provider_id.clone(),
                    api_key,
                })
            }
            AuthSetupOverlay::ProviderSelector(_) | AuthSetupOverlay::LogoutSelector(_) => None,
        }
    }

    fn cancel_auth_setup(&mut self) -> Option<AppCommand> {
        self.auth_setup_overlay.take()?;
        Some(AppCommand::CancelAuthSetup)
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
