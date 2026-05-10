use std::fmt;

use serde::{Deserialize, Serialize, Serializer, ser::SerializeStruct};
use thiserror::Error;

#[derive(Clone, PartialEq, Eq, Error)]
pub enum ProviderError {
    MissingAuth { message: String },
    InvalidRequest { message: String },
    Transport { message: String },
    Http { status: u16, message: String },
    MalformedStream { message: String },
    UnsupportedCapability { message: String },
    Provider { message: String },
}

impl fmt::Debug for ProviderError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut debug = formatter.debug_struct("ProviderError");
        debug.field("kind", &self.kind());
        debug.field("message", &self.redacted_message());
        if let Self::Http { status, .. } = self {
            debug.field("status", status);
        }
        debug.finish()
    }
}

impl ProviderError {
    #[must_use]
    pub fn message(&self) -> String {
        self.redacted_message()
    }

    fn raw_message(&self) -> &str {
        match self {
            Self::MissingAuth { message }
            | Self::InvalidRequest { message }
            | Self::Transport { message }
            | Self::Http { message, .. }
            | Self::MalformedStream { message }
            | Self::UnsupportedCapability { message }
            | Self::Provider { message } => message,
        }
    }

    #[must_use]
    pub fn kind(&self) -> &'static str {
        match self {
            Self::MissingAuth { .. } => "missing_auth",
            Self::InvalidRequest { .. } => "invalid_request",
            Self::Transport { .. } => "transport",
            Self::Http { .. } => "http",
            Self::MalformedStream { .. } => "malformed_stream",
            Self::UnsupportedCapability { .. } => "unsupported_capability",
            Self::Provider { .. } => "provider",
        }
    }

    fn redacted_message(&self) -> String {
        redact_secret_like_values(self.raw_message())
    }
}

impl fmt::Display for ProviderError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.redacted_message())
    }
}

impl Serialize for ProviderError {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let field_count = if matches!(self, Self::Http { .. }) {
            3
        } else {
            2
        };
        let mut state = serializer.serialize_struct("ProviderError", field_count)?;

        state.serialize_field("kind", self.kind())?;
        state.serialize_field("message", &self.redacted_message())?;
        if let Self::Http { status, .. } = self {
            state.serialize_field("status", status)?;
        }
        state.end()
    }
}

impl<'de> Deserialize<'de> for ProviderError {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let object = ProviderErrorObject::deserialize(deserializer)?;
        let message = redact_secret_like_values(&object.message);

        match object.kind.as_str() {
            "missing_auth" => Ok(Self::MissingAuth { message }),
            "invalid_request" => Ok(Self::InvalidRequest { message }),
            "transport" => Ok(Self::Transport { message }),
            "http" => Ok(Self::Http {
                status: object
                    .status
                    .ok_or_else(|| serde::de::Error::missing_field("status"))?,
                message,
            }),
            "malformed_stream" => Ok(Self::MalformedStream { message }),
            "unsupported_capability" => Ok(Self::UnsupportedCapability { message }),
            "provider" => Ok(Self::Provider { message }),
            _ => Err(serde::de::Error::unknown_variant(
                &object.kind,
                &[
                    "missing_auth",
                    "invalid_request",
                    "transport",
                    "http",
                    "malformed_stream",
                    "unsupported_capability",
                    "provider",
                ],
            )),
        }
    }
}

#[derive(Debug, Deserialize)]
struct ProviderErrorObject {
    kind: String,
    message: String,
    status: Option<u16>,
}

fn redact_secret_like_values(input: &str) -> String {
    let mut redacted = input.to_owned();

    for prefix in [
        "authorization: Bearer ",
        "Authorization: Bearer ",
        "authorization: bearer ",
        "Authorization: bearer ",
        "Bearer ",
        "bearer ",
        "api_key=",
        "API_KEY=",
        "OPENAI_API_KEY=",
        "openai_api_key=",
        "api_key: ",
        "API_KEY: ",
        "apiKey: ",
        "apiKey=",
        "api-key: ",
        "API-Key: ",
        "x-api-key: ",
        "X-API-Key: ",
        "\"api_key\":\"",
        "\"apiKey\":\"",
        "\"OPENAI_API_KEY\":\"",
    ] {
        redacted = redact_after_prefix(&redacted, prefix);
    }

    redacted
}

fn redact_after_prefix(input: &str, prefix: &str) -> String {
    let mut output = String::with_capacity(input.len());
    let mut remaining = input;

    while let Some(index) = remaining.find(prefix) {
        let token_start = index + prefix.len();
        let token_end = token_start
            + remaining[token_start..]
                .find(|character: char| {
                    character.is_ascii_whitespace() || matches!(character, ',' | ';' | '"' | '\'')
                })
                .unwrap_or(remaining[token_start..].len());

        output.push_str(&remaining[..token_start]);
        output.push_str("[REDACTED]");
        remaining = &remaining[token_end..];
    }

    output.push_str(remaining);
    output
}
