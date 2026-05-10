use thiserror::Error;

#[derive(Debug, Error)]
pub enum OpenAiError {
    #[error("invalid OpenAI request: {message}")]
    InvalidRequest { message: String },
    #[error("invalid OpenAI URL: {message}")]
    InvalidUrl { message: String },
    #[error("failed to serialize OpenAI request: {source}")]
    Serialization {
        #[from]
        source: serde_json::Error,
    },
}
