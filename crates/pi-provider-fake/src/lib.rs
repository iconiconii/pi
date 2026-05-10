#![forbid(unsafe_code)]

use std::{
    collections::VecDeque,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use async_trait::async_trait;
use futures::stream;
use pi_agent_types::{
    content::AssistantContentPart,
    provider::{
        ProviderClient, ProviderError, ProviderEvent, ProviderEventStream, ProviderRequest,
    },
    tool::ToolCall,
};

pub use pi_agent_types::provider::StopReason;

#[derive(Debug, Clone, PartialEq)]
pub enum FakeStep {
    Text(String),
    Thinking(String),
    Content(Vec<AssistantContentPart>),
    ToolCall(ToolCall),
    Stop(StopReason),
    Error(String),
}

#[derive(Debug, Clone, Default)]
pub struct FakeProvider {
    fallback_steps: Vec<FakeStep>,
    step_sequences: Arc<Mutex<VecDeque<Vec<FakeStep>>>>,
    requests: Arc<Mutex<Vec<ProviderRequest>>>,
}

impl FakeProvider {
    #[must_use]
    pub fn new(steps: Vec<FakeStep>) -> Self {
        Self {
            fallback_steps: steps,
            step_sequences: Arc::default(),
            requests: Arc::default(),
        }
    }

    #[must_use]
    pub fn sequence(step_sequences: Vec<Vec<FakeStep>>) -> Self {
        Self {
            fallback_steps: step_sequences.last().cloned().unwrap_or_default(),
            step_sequences: Arc::new(Mutex::new(step_sequences.into())),
            requests: Arc::default(),
        }
    }

    #[must_use]
    pub fn steps(&self) -> &[FakeStep] {
        &self.fallback_steps
    }

    #[must_use]
    pub fn requests(&self) -> Vec<ProviderRequest> {
        self.request_log().clone()
    }

    #[must_use]
    pub fn take_requests(&self) -> Vec<ProviderRequest> {
        std::mem::take(&mut *self.request_log())
    }

    fn next_steps(&self) -> Vec<FakeStep> {
        self.step_sequences
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pop_front()
            .unwrap_or_else(|| self.fallback_steps.clone())
    }

    fn request_log(&self) -> MutexGuard<'_, Vec<ProviderRequest>> {
        self.requests.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[async_trait]
impl ProviderClient for FakeProvider {
    async fn stream(&self, request: ProviderRequest) -> Result<ProviderEventStream, ProviderError> {
        self.request_log().push(request);

        let events = self.next_steps().into_iter().map(|step| match step {
            FakeStep::Text(text) => Ok(ProviderEvent::TextDelta { text }),
            FakeStep::Thinking(text) => Ok(ProviderEvent::ThinkingDelta { text }),
            FakeStep::Content(content) => Ok(ProviderEvent::Content { content }),
            FakeStep::ToolCall(tool_call) => Ok(ProviderEvent::ToolCall(tool_call)),
            FakeStep::Stop(reason) => Ok(ProviderEvent::Stop { reason }),
            FakeStep::Error(message) => Err(ProviderError {
                message,
                code: Some("fake_provider".into()),
            }),
        });

        Ok(Box::pin(stream::iter(events)))
    }
}
