#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MockOpenAiResponse {
    pub status: u16,
    pub body: String,
}

impl MockOpenAiResponse {
    #[must_use]
    pub fn new(status: u16, body: impl Into<String>) -> Self {
        Self {
            status,
            body: body.into(),
        }
    }
}
