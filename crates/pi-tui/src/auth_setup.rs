#![forbid(unsafe_code)]

use std::fmt;

use pi_app_core::{CoreAuthSource, CoreProviderSetupRow};

use crate::selector::SelectorState;

#[derive(Clone, Eq, PartialEq)]
pub struct SecretInput {
    value: String,
}

impl SecretInput {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            value: String::new(),
        }
    }

    #[must_use]
    pub fn value(&self) -> &str {
        &self.value
    }

    #[must_use]
    pub fn masked(&self) -> String {
        "*".repeat(self.value.chars().count())
    }

    pub fn push_char(&mut self, character: char) {
        self.value.push(character);
    }

    pub fn push_str(&mut self, value: &str) {
        self.value.push_str(value);
    }

    pub fn delete_backward(&mut self) {
        let _ = self.value.pop();
    }

    /// Returns the entered secret when it is non-empty after trimming.
    ///
    /// # Errors
    ///
    /// Returns [`TuiAuthSetupError::EmptyApiKey`] when the secret contains only
    /// whitespace.
    pub fn validated_value(&self) -> Result<&str, TuiAuthSetupError> {
        if self.value.trim().is_empty() {
            return Err(TuiAuthSetupError::EmptyApiKey);
        }

        Ok(&self.value)
    }
}

impl Default for SecretInput {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Debug for SecretInput {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("SecretInput")
            .field("value", &"<redacted>")
            .field("char_count", &self.value.chars().count())
            .finish()
    }
}

#[derive(Debug, Clone, Eq, PartialEq, thiserror::Error)]
pub enum TuiAuthSetupError {
    #[error("API key cannot be empty")]
    EmptyApiKey,
}

#[derive(Debug, Clone, Eq, PartialEq)]
pub struct AuthProviderRow {
    provider_id: String,
    provider_name: String,
    status: String,
    detail: String,
}

impl AuthProviderRow {
    #[must_use]
    pub fn new(
        provider_id: impl Into<String>,
        provider_name: impl Into<String>,
        status: impl Into<String>,
        detail: impl Into<String>,
    ) -> Self {
        Self {
            provider_id: provider_id.into(),
            provider_name: provider_name.into(),
            status: status.into(),
            detail: detail.into(),
        }
    }

    #[must_use]
    pub fn provider_id(&self) -> &str {
        &self.provider_id
    }

    #[must_use]
    pub fn provider_name(&self) -> &str {
        &self.provider_name
    }

    #[must_use]
    pub fn label(&self) -> &str {
        &self.provider_name
    }

    #[must_use]
    pub fn display_line(&self) -> String {
        if self.detail.is_empty() {
            return format!("{} - {}", self.provider_name, self.status);
        }

        format!("{} - {} - {}", self.provider_name, self.status, self.detail)
    }
}

impl From<CoreProviderSetupRow> for AuthProviderRow {
    fn from(row: CoreProviderSetupRow) -> Self {
        let status = match row.selected_auth_source {
            Some(CoreAuthSource::Environment) => "env: OPENAI_API_KEY".to_owned(),
            Some(CoreAuthSource::AuthFile) => "configured".to_owned(),
            None => "unconfigured".to_owned(),
        };
        let detail = match row.default_model_id {
            Some(model) => format!("{} prompt models, default {model}", row.prompt_model_count),
            None => format!("{} prompt models", row.prompt_model_count),
        };

        Self::new(row.provider_id, row.provider_display_name, status, detail)
    }
}

#[derive(Debug, Clone, Eq, PartialEq)]
pub enum AuthSetupMode {
    ProviderSelector,
    ApiKeyEntry {
        provider_id: String,
        provider_name: String,
    },
    LogoutSelector,
}

#[derive(Debug, Clone, Eq, PartialEq)]
pub enum AuthSetupOverlay {
    ProviderSelector(SelectorState<AuthProviderRow>),
    ApiKeyEntry {
        provider_id: String,
        provider_name: String,
        secret_input: SecretInput,
    },
    LogoutSelector(SelectorState<AuthProviderRow>),
}

impl AuthSetupOverlay {
    #[must_use]
    pub fn mode(&self) -> AuthSetupMode {
        match self {
            Self::ProviderSelector(_) => AuthSetupMode::ProviderSelector,
            Self::ApiKeyEntry {
                provider_id,
                provider_name,
                ..
            } => AuthSetupMode::ApiKeyEntry {
                provider_id: provider_id.clone(),
                provider_name: provider_name.clone(),
            },
            Self::LogoutSelector(_) => AuthSetupMode::LogoutSelector,
        }
    }

    #[must_use]
    pub fn title(&self) -> &'static str {
        match self {
            Self::ProviderSelector(_) => "Login Provider",
            Self::ApiKeyEntry { .. } => "OpenAI API Key",
            Self::LogoutSelector(_) => "Logout Provider",
        }
    }

    #[must_use]
    pub fn selector_state(&self) -> Option<&SelectorState<AuthProviderRow>> {
        match self {
            Self::ProviderSelector(state) | Self::LogoutSelector(state) => Some(state),
            Self::ApiKeyEntry { .. } => None,
        }
    }

    pub fn selector_state_mut(&mut self) -> Option<&mut SelectorState<AuthProviderRow>> {
        match self {
            Self::ProviderSelector(state) | Self::LogoutSelector(state) => Some(state),
            Self::ApiKeyEntry { .. } => None,
        }
    }

    #[must_use]
    pub fn secret_input(&self) -> Option<&SecretInput> {
        match self {
            Self::ApiKeyEntry { secret_input, .. } => Some(secret_input),
            Self::ProviderSelector(_) | Self::LogoutSelector(_) => None,
        }
    }

    pub fn secret_input_mut(&mut self) -> Option<&mut SecretInput> {
        match self {
            Self::ApiKeyEntry { secret_input, .. } => Some(secret_input),
            Self::ProviderSelector(_) | Self::LogoutSelector(_) => None,
        }
    }
}
