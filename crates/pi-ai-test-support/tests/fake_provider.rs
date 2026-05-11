use futures::StreamExt;
use pi_ai_provider::{ProviderClient, ProviderError, ProviderRequest};
use pi_ai_test_support::{FakeProvider, FakeStep};
use pi_ai_types::{
    content::{AssistantContentPart, UserContent},
    message::{AiMessage, UserMessage},
    model::{ModelId, ProviderId},
    stream::{AiStreamEvent, StopReason},
    tool::ToolCall,
};
use serde_json::{Map, json};

#[tokio::test]
async fn text_script_emits_text_then_stop() {
    let provider = FakeProvider::new(vec![
        FakeStep::Text("hello".into()),
        FakeStep::Stop(StopReason::Stop),
    ]);

    let mut stream = provider.stream(empty_request()).await.unwrap();

    assert_eq!(
        stream.next().await.unwrap().unwrap(),
        AiStreamEvent::TextDelta {
            text: "hello".into()
        }
    );
    assert_eq!(
        stream.next().await.unwrap().unwrap(),
        AiStreamEvent::Stop {
            reason: StopReason::Stop
        }
    );
    assert!(stream.next().await.is_none());
}

#[tokio::test]
async fn thinking_and_content_scripts_emit_stream_events() {
    let content = vec![AssistantContentPart::Text {
        text: "complete".into(),
        text_signature: None,
    }];
    let provider = FakeProvider::new(vec![
        FakeStep::Thinking("plan".into()),
        FakeStep::Content(content.clone()),
    ]);

    let mut stream = provider.stream(empty_request()).await.unwrap();

    assert_eq!(
        stream.next().await.unwrap().unwrap(),
        AiStreamEvent::ThinkingDelta {
            text: "plan".into()
        }
    );
    assert_eq!(
        stream.next().await.unwrap().unwrap(),
        AiStreamEvent::Content { content }
    );
    assert!(stream.next().await.is_none());
}

#[tokio::test]
async fn tool_script_emits_tool_call_then_stop() {
    let tool_call = ToolCall {
        id: "call-1".into(),
        name: "Read".into(),
        arguments: args_map([("path", json!("README.md"))]),
        thought_signature: None,
    };
    let provider = FakeProvider::new(vec![
        FakeStep::ToolCall(tool_call.clone()),
        FakeStep::Stop(StopReason::ToolUse),
    ]);

    let mut stream = provider.stream(empty_request()).await.unwrap();

    assert_eq!(
        stream.next().await.unwrap().unwrap(),
        AiStreamEvent::ToolCall(tool_call)
    );
    assert_eq!(
        stream.next().await.unwrap().unwrap(),
        AiStreamEvent::Stop {
            reason: StopReason::ToolUse
        }
    );
    assert!(stream.next().await.is_none());
}

#[tokio::test]
async fn error_script_emits_provider_error() {
    let provider = FakeProvider::new(vec![FakeStep::Error("script failed".into())]);

    let mut stream = provider.stream(empty_request()).await.unwrap();
    let error = stream.next().await.unwrap().unwrap_err();

    assert_eq!(
        error,
        ProviderError::Provider {
            message: "script failed".into()
        }
    );
    assert!(stream.next().await.is_none());
}

#[tokio::test]
async fn records_provider_requests() {
    let provider = FakeProvider::new(vec![FakeStep::Stop(StopReason::Stop)]);
    let request = ProviderRequest {
        model: ModelId {
            provider: ProviderId("fake".into()),
            id: "fake-model".into(),
        },
        system_prompt: None,
        messages: vec![AiMessage::User(UserMessage {
            content: UserContent::Text("hello".into()),
            timestamp: 10,
        })],
        tools: Vec::new(),
        thinking_level: None,
    };

    let mut stream = provider.stream(request.clone()).await.unwrap();
    while stream.next().await.is_some() {}

    assert_eq!(provider.requests(), vec![request.clone()]);
    assert_eq!(provider.take_requests(), vec![request]);
    assert!(provider.requests().is_empty());
}

#[tokio::test]
async fn sequence_uses_next_script_per_request_then_repeats_last_script() {
    let provider = FakeProvider::sequence(vec![
        vec![FakeStep::Text("first".into())],
        vec![FakeStep::Text("second".into())],
    ]);

    assert_eq!(next_text(&provider).await, "first");
    assert_eq!(next_text(&provider).await, "second");
    assert_eq!(next_text(&provider).await, "second");
}

fn empty_request() -> ProviderRequest {
    ProviderRequest {
        model: ModelId {
            provider: ProviderId("fake".into()),
            id: "fake-model".into(),
        },
        system_prompt: None,
        messages: Vec::new(),
        tools: Vec::new(),
        thinking_level: None,
    }
}

fn args_map<const N: usize>(
    entries: [(&str, serde_json::Value); N],
) -> Map<String, serde_json::Value> {
    entries
        .into_iter()
        .map(|(key, value)| (key.to_string(), value))
        .collect()
}

async fn next_text(provider: &FakeProvider) -> String {
    let mut stream = provider.stream(empty_request()).await.unwrap();
    let Some(Ok(AiStreamEvent::TextDelta { text })) = stream.next().await else {
        panic!("expected text delta");
    };
    text
}
