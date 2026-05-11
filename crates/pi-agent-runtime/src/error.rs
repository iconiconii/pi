use pi_ai_provider::ProviderError;
use pi_session::SessionError;

#[derive(Debug, thiserror::Error)]
pub enum RuntimeError {
    #[error("session error: {0}")]
    Session(#[from] SessionError),
    #[error("provider error: {0}")]
    Provider(#[from] ProviderError),
    #[error("event sink error: {message}")]
    EventSink { message: String },
    #[error("maximum tool iterations reached: {max}")]
    MaxToolIterations { max: usize },
    #[error("prompt was aborted")]
    Aborted,
}
