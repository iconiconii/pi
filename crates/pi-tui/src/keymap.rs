#![forbid(unsafe_code)]

use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, Eq, PartialEq, Ord, PartialOrd)]
pub enum TuiAction {
    OpenLogin,
    OpenLogout,
    OpenSessionSelector,
    OpenModelSelector,
    SubmitPrompt,
    InsertNewline,
    AbortPrompt,
    Quit,
    ClearInput,
    DeleteBackward,
    MoveCursorLeft,
    MoveCursorRight,
    MoveCursorStart,
    MoveCursorEnd,
    ScrollTranscriptPageUp,
    ScrollTranscriptPageDown,
    ScrollTranscriptToTop,
    ScrollTranscriptToBottom,
    SelectorMoveUp,
    SelectorMoveDown,
    SelectorPageUp,
    SelectorPageDown,
    SelectorHome,
    SelectorEnd,
    SelectorConfirm,
    SelectorCancel,
    SelectorDeleteBackward,
    AuthSubmit,
    AuthCancel,
    AuthDeleteBackward,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq, Ord, PartialOrd)]
pub enum KeymapMode {
    Normal,
    Selector,
    AuthEntry,
}

#[derive(Debug, Clone, Eq, PartialEq, thiserror::Error)]
pub enum KeymapError {
    #[error("duplicate key binding for {key}")]
    DuplicateBinding {
        key: String,
        actions: Vec<TuiAction>,
    },
}

#[derive(Debug, Clone, Eq, PartialEq)]
pub struct Keymap {
    bindings: BTreeMap<KeymapMode, BTreeMap<String, TuiAction>>,
}

impl Keymap {
    /// Builds a keymap with user bindings replacing defaults per action.
    ///
    /// # Errors
    ///
    /// Returns [`KeymapError::DuplicateBinding`] when the same key is assigned to
    /// more than one action.
    pub fn with_user_bindings<I, K>(bindings: I) -> Result<Self, KeymapError>
    where
        I: IntoIterator<Item = (TuiAction, Vec<K>)>,
        K: AsRef<str>,
    {
        let mut keys_by_mode = default_keys_by_mode();

        for (action, keys) in bindings {
            let keys_by_action = keys_by_mode.entry(action.default_mode()).or_default();
            keys_by_action.insert(
                action,
                keys.into_iter()
                    .map(|key| normalize_key_id(key.as_ref()))
                    .collect(),
            );
        }

        Self::from_keys_by_mode(keys_by_mode)
    }

    #[must_use]
    pub fn resolve(&self, key_id: &str) -> Option<TuiAction> {
        self.resolve_in_mode(key_id, KeymapMode::Normal)
    }

    #[must_use]
    pub fn resolve_in_mode(&self, key_id: &str, mode: KeymapMode) -> Option<TuiAction> {
        self.bindings
            .get(&mode)?
            .get(&normalize_key_id(key_id))
            .copied()
    }

    fn from_keys_by_mode(
        keys_by_mode: BTreeMap<KeymapMode, BTreeMap<TuiAction, Vec<String>>>,
    ) -> Result<Self, KeymapError> {
        let mut bindings = BTreeMap::new();

        for (mode, keys_by_action) in keys_by_mode {
            let mut mode_bindings = BTreeMap::new();
            let mut claims: BTreeMap<String, Vec<TuiAction>> = BTreeMap::new();

            for (action, keys) in keys_by_action {
                for key in keys {
                    claims.entry(key).or_default().push(action);
                }
            }

            for (key, actions) in claims {
                if actions.len() > 1 {
                    return Err(KeymapError::DuplicateBinding { key, actions });
                }

                let Some(action) = actions.first() else {
                    continue;
                };
                mode_bindings.insert(key, *action);
            }

            bindings.insert(mode, mode_bindings);
        }

        Ok(Self { bindings })
    }
}

impl TuiAction {
    const fn default_mode(self) -> KeymapMode {
        match self {
            Self::SelectorMoveUp
            | Self::SelectorMoveDown
            | Self::SelectorPageUp
            | Self::SelectorPageDown
            | Self::SelectorHome
            | Self::SelectorEnd
            | Self::SelectorConfirm
            | Self::SelectorCancel
            | Self::SelectorDeleteBackward => KeymapMode::Selector,
            Self::AuthSubmit | Self::AuthCancel | Self::AuthDeleteBackward => KeymapMode::AuthEntry,
            Self::OpenLogin
            | Self::OpenLogout
            | Self::OpenSessionSelector
            | Self::OpenModelSelector
            | Self::SubmitPrompt
            | Self::InsertNewline
            | Self::AbortPrompt
            | Self::Quit
            | Self::ClearInput
            | Self::DeleteBackward
            | Self::MoveCursorLeft
            | Self::MoveCursorRight
            | Self::MoveCursorStart
            | Self::MoveCursorEnd
            | Self::ScrollTranscriptPageUp
            | Self::ScrollTranscriptPageDown
            | Self::ScrollTranscriptToTop
            | Self::ScrollTranscriptToBottom => KeymapMode::Normal,
        }
    }
}

impl Default for Keymap {
    fn default() -> Self {
        Self::from_keys_by_mode(default_keys_by_mode())
            .expect("default TUI keymap should not contain duplicate bindings")
    }
}

fn default_keys_by_mode() -> BTreeMap<KeymapMode, BTreeMap<TuiAction, Vec<String>>> {
    BTreeMap::from([
        (KeymapMode::Normal, default_normal_keys_by_action()),
        (KeymapMode::Selector, default_selector_keys_by_action()),
        (KeymapMode::AuthEntry, default_auth_entry_keys_by_action()),
    ])
}

fn default_normal_keys_by_action() -> BTreeMap<TuiAction, Vec<String>> {
    BTreeMap::from([
        (TuiAction::OpenLogin, keys(["ctrl+l"])),
        (TuiAction::OpenLogout, keys(["ctrl+o"])),
        (TuiAction::OpenSessionSelector, keys(["ctrl+s"])),
        (TuiAction::OpenModelSelector, keys(["ctrl+m", "alt+m"])),
        (TuiAction::SubmitPrompt, keys(["enter"])),
        (TuiAction::InsertNewline, keys(["shift+enter"])),
        (TuiAction::AbortPrompt, keys(["escape"])),
        (TuiAction::Quit, keys(["ctrl+d"])),
        (TuiAction::ClearInput, keys(["ctrl+c"])),
        (TuiAction::DeleteBackward, keys(["backspace"])),
        (TuiAction::MoveCursorLeft, keys(["left", "ctrl+b"])),
        (TuiAction::MoveCursorRight, keys(["right", "ctrl+f"])),
        (TuiAction::MoveCursorStart, keys(["home", "ctrl+a"])),
        (TuiAction::MoveCursorEnd, keys(["end", "ctrl+e"])),
        (TuiAction::ScrollTranscriptPageUp, keys(["pageup"])),
        (TuiAction::ScrollTranscriptPageDown, keys(["pagedown"])),
        (TuiAction::ScrollTranscriptToTop, keys(["ctrl+home"])),
        (TuiAction::ScrollTranscriptToBottom, keys(["ctrl+end"])),
    ])
}

fn default_auth_entry_keys_by_action() -> BTreeMap<TuiAction, Vec<String>> {
    BTreeMap::from([
        (TuiAction::AuthSubmit, keys(["enter"])),
        (TuiAction::AuthCancel, keys(["escape"])),
        (TuiAction::AuthDeleteBackward, keys(["backspace"])),
    ])
}

fn default_selector_keys_by_action() -> BTreeMap<TuiAction, Vec<String>> {
    BTreeMap::from([
        (TuiAction::SelectorMoveUp, keys(["up"])),
        (TuiAction::SelectorMoveDown, keys(["down"])),
        (TuiAction::SelectorPageUp, keys(["pageup"])),
        (TuiAction::SelectorPageDown, keys(["pagedown"])),
        (TuiAction::SelectorHome, keys(["home"])),
        (TuiAction::SelectorEnd, keys(["end"])),
        (TuiAction::SelectorConfirm, keys(["enter"])),
        (TuiAction::SelectorCancel, keys(["escape"])),
        (TuiAction::SelectorDeleteBackward, keys(["backspace"])),
    ])
}

fn keys<const N: usize>(values: [&str; N]) -> Vec<String> {
    values.into_iter().map(normalize_key_id).collect()
}

fn normalize_key_id(key_id: &str) -> String {
    key_id.trim().to_ascii_lowercase()
}
