#![forbid(unsafe_code)]

use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, Eq, PartialEq, Ord, PartialOrd)]
pub enum TuiAction {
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
    bindings: BTreeMap<String, TuiAction>,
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
        let mut keys_by_action = default_keys_by_action();

        for (action, keys) in bindings {
            keys_by_action.insert(
                action,
                keys.into_iter()
                    .map(|key| normalize_key_id(key.as_ref()))
                    .collect(),
            );
        }

        Self::from_keys_by_action(keys_by_action)
    }

    #[must_use]
    pub fn resolve(&self, key_id: &str) -> Option<TuiAction> {
        self.bindings.get(&normalize_key_id(key_id)).copied()
    }

    fn from_keys_by_action(
        keys_by_action: BTreeMap<TuiAction, Vec<String>>,
    ) -> Result<Self, KeymapError> {
        let mut bindings = BTreeMap::new();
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
            bindings.insert(key, *action);
        }

        Ok(Self { bindings })
    }
}

impl Default for Keymap {
    fn default() -> Self {
        Self::from_keys_by_action(default_keys_by_action())
            .expect("default TUI keymap should not contain duplicate bindings")
    }
}

fn default_keys_by_action() -> BTreeMap<TuiAction, Vec<String>> {
    BTreeMap::from([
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
    ])
}

fn keys<const N: usize>(values: [&str; N]) -> Vec<String> {
    values.into_iter().map(normalize_key_id).collect()
}

fn normalize_key_id(key_id: &str) -> String {
    key_id.trim().to_ascii_lowercase()
}
