use futures::{StreamExt, stream};
use pi_ai_provider::{ProviderError, ProviderEventStream, ProviderRequest};
use pi_ai_types::{
    content::UserContent,
    message::{AiMessage, UserMessage},
    model::{ModelId, ProviderId, ThinkingLevel},
    stream::AiStreamEvent,
    tool::ToolDefinition,
};
use serde_json::json;

#[test]
fn provider_request_serializes_model_messages_tools_and_thinking_level() {
    let request = ProviderRequest {
        model: ModelId {
            provider: ProviderId("openai".into()),
            id: "gpt-5".into(),
        },
        system_prompt: Some("You are concise.".into()),
        messages: vec![AiMessage::User(UserMessage {
            content: UserContent::Text("hello".into()),
            timestamp: 123,
        })],
        tools: vec![ToolDefinition {
            name: "read".into(),
            description: "Read a file".into(),
            schema: json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string" }
                }
            }),
        }],
        thinking_level: Some(ThinkingLevel::High),
    };

    assert_eq!(
        serde_json::to_value(&request).unwrap(),
        json!({
            "model": {
                "provider": "openai",
                "id": "gpt-5"
            },
            "systemPrompt": "You are concise.",
            "messages": [
                {
                    "role": "user",
                    "content": "hello",
                    "timestamp": 123
                }
            ],
            "tools": [
                {
                    "name": "read",
                    "description": "Read a file",
                    "schema": {
                        "type": "object",
                        "properties": {
                            "path": { "type": "string" }
                        }
                    }
                }
            ],
            "thinkingLevel": "high"
        })
    );
}

#[test]
fn provider_request_defaults_tools_and_omits_missing_thinking_level() {
    let request = ProviderRequest {
        model: ModelId {
            provider: ProviderId("openai".into()),
            id: "gpt-5".into(),
        },
        system_prompt: None,
        messages: Vec::new(),
        tools: Vec::new(),
        thinking_level: None,
    };

    let value = serde_json::to_value(&request).unwrap();

    assert_eq!(value["tools"], json!([]));
    assert!(value.get("systemPrompt").is_none());
    assert!(value.get("thinkingLevel").is_none());

    let decoded: ProviderRequest = serde_json::from_value(json!({
        "model": {
            "provider": "openai",
            "id": "gpt-5"
        },
        "messages": []
    }))
    .unwrap();

    assert_eq!(decoded.system_prompt, None);
    assert_eq!(decoded.tools, Vec::new());
    assert_eq!(decoded.thinking_level, None);
}

#[test]
fn provider_error_redacts_secret_like_values() {
    let error = ProviderError::Transport {
        message: concat!(
            "request failed with authorization: Bearer sk-test-secret, ",
            "OPENAI_API_KEY=sk-env-secret, ",
            "api_key: sk-header-secret, ",
            "\"api_key\":\"sk-json-secret\"",
        )
        .into(),
    };

    let display = error.to_string();
    let message = error.message();
    let value = serde_json::to_value(&error).unwrap();
    let serialized = serde_json::to_string(&error).unwrap();
    let debug = format!("{error:?}");

    assert!(message.contains("authorization: Bearer [REDACTED]"));
    assert!(message.contains("OPENAI_API_KEY=[REDACTED]"));
    assert!(message.contains("api_key: [REDACTED]"));
    assert!(message.contains("\"api_key\":\"[REDACTED]\""));
    assert!(display.contains("authorization: Bearer [REDACTED]"));
    assert!(display.contains("OPENAI_API_KEY=[REDACTED]"));
    assert!(display.contains("api_key: [REDACTED]"));
    assert!(display.contains("\"api_key\":\"[REDACTED]\""));
    for secret in [
        "sk-test-secret",
        "sk-env-secret",
        "sk-header-secret",
        "sk-json-secret",
    ] {
        assert!(!message.contains(secret));
        assert!(!debug.contains(secret));
        assert!(!display.contains(secret));
        assert!(!serialized.contains(secret));
    }
    assert_eq!(value["kind"], json!("transport"));
    assert!(value.get("status").is_none());
}

#[test]
fn provider_error_round_trips_stable_object_json() {
    let error = ProviderError::Http {
        status: 401,
        message: "authorization: Bearer sk-test-secret".into(),
    };

    let value = serde_json::to_value(&error).unwrap();

    assert_eq!(
        value,
        json!({
            "kind": "http",
            "message": "authorization: Bearer [REDACTED]",
            "status": 401
        })
    );

    let decoded: ProviderError = serde_json::from_value(value).unwrap();

    assert_eq!(
        decoded,
        ProviderError::Http {
            status: 401,
            message: "authorization: Bearer [REDACTED]".into(),
        }
    );
}

#[test]
fn provider_event_stream_type_compiles_with_fake_stream() {
    let events: ProviderEventStream = Box::pin(stream::iter([Ok(AiStreamEvent::TextDelta {
        text: "hello".into(),
    })]));

    let collected = futures::executor::block_on(events.collect::<Vec<_>>());

    assert_eq!(
        collected,
        vec![Ok(AiStreamEvent::TextDelta {
            text: "hello".into()
        })]
    );
}
