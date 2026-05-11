use std::{
    collections::VecDeque,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use async_trait::async_trait;
use futures::stream;
use pi_ai_provider::{ProviderClient, ProviderError, ProviderEventStream, ProviderRequest};
use pi_ai_types::{
    content::{AssistantContentPart, UserContent, UserContentPart},
    message::AiMessage,
    stream::{AiStreamEvent, StopReason},
    tool::ToolCall,
};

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
            FakeStep::Text(text) => Ok(AiStreamEvent::TextDelta { text }),
            FakeStep::Thinking(text) => Ok(AiStreamEvent::ThinkingDelta { text }),
            FakeStep::Content(content) => Ok(AiStreamEvent::Content { content }),
            FakeStep::ToolCall(tool_call) => Ok(AiStreamEvent::ToolCall(tool_call)),
            FakeStep::Stop(reason) => Ok(AiStreamEvent::Stop { reason }),
            FakeStep::Error(message) => Err(ProviderError::Provider { message }),
        });

        Ok(Box::pin(stream::iter(events)))
    }
}

#[derive(Debug, Clone, Default)]
pub struct EchoProvider {
    requests: Arc<Mutex<Vec<ProviderRequest>>>,
}

impl EchoProvider {
    #[must_use]
    pub fn requests(&self) -> Vec<ProviderRequest> {
        self.request_log().clone()
    }

    fn request_log(&self) -> MutexGuard<'_, Vec<ProviderRequest>> {
        self.requests.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[async_trait]
impl ProviderClient for EchoProvider {
    async fn stream(&self, request: ProviderRequest) -> Result<ProviderEventStream, ProviderError> {
        let text = latest_user_text(&request).unwrap_or_default();
        self.request_log().push(request);

        Ok(Box::pin(stream::iter([
            Ok(AiStreamEvent::TextDelta { text }),
            Ok(AiStreamEvent::Stop {
                reason: StopReason::Stop,
            }),
        ])))
    }
}

fn latest_user_text(request: &ProviderRequest) -> Option<String> {
    request.messages.iter().rev().find_map(|message| {
        if let AiMessage::User(user) = message {
            return user_content_text(&user.content);
        }

        None
    })
}

fn user_content_text(content: &UserContent) -> Option<String> {
    match content {
        UserContent::Text(text) => Some(text.clone()),
        UserContent::Parts(parts) => {
            let text = parts
                .iter()
                .filter_map(|part| match part {
                    UserContentPart::Text { text, .. } => Some(text.as_str()),
                    UserContentPart::Image { .. } => None,
                })
                .collect::<String>();
            if text.is_empty() { None } else { Some(text) }
        }
    }
}
