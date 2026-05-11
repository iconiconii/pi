use futures::StreamExt;
use pi_ai_provider::{ProviderClient, ProviderError, ProviderRequest};
use pi_ai_test_support::{openai_error_body, openai_text_stream, openai_tool_call_stream};
use pi_ai_types::{
    content::UserContent,
    message::{AiMessage, UserMessage},
    model::{ModelId, ProviderId},
    stream::{AiStreamEvent, StopReason},
    tool::ToolCall,
};
use pi_auth_config::{OpenAiAuth, SecretString};
use pi_provider_openai::OpenAiProvider;
use serde_json::{Map, Value, json};
use url::Url;
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{header_exists, method, path},
};

const API_KEY: &str = "sk-test-secret-task-10";

#[tokio::test]
async fn streams_text_events_from_successful_sse_response() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/responses"))
        .and(header_exists("authorization"))
        .respond_with(sse_response(openai_text_stream()))
        .expect(1)
        .mount(&server)
        .await;
    let provider = provider_for(&server);

    let events = collect_events(provider.stream(text_request()).await.unwrap()).await;

    assert_eq!(
        events,
        vec![
            AiStreamEvent::TextDelta {
                text: "Hello ".into(),
            },
            AiStreamEvent::TextDelta {
                text: "from fixture".into(),
            },
            AiStreamEvent::Stop {
                reason: StopReason::Stop,
            },
        ]
    );
}

#[tokio::test]
async fn streams_tool_call_events_from_successful_sse_response() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/responses"))
        .and(header_exists("authorization"))
        .respond_with(sse_response(openai_tool_call_stream()))
        .expect(1)
        .mount(&server)
        .await;
    let provider = provider_for(&server);

    let events = collect_events(provider.stream(text_request()).await.unwrap()).await;

    assert_eq!(
        events,
        vec![
            AiStreamEvent::ToolCall(ToolCall {
                id: "call_fixture|fc_fixture".into(),
                name: "read_file".into(),
                arguments: args_map([("path", json!("README.md"))]),
                thought_signature: None,
            }),
            AiStreamEvent::Stop {
                reason: StopReason::ToolUse,
            },
        ]
    );
}

#[tokio::test]
async fn maps_http_unauthorized_error_body_to_typed_provider_error_without_secret() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/responses"))
        .and(header_exists("authorization"))
        .respond_with(
            ResponseTemplate::new(401)
                .insert_header("content-type", "application/json")
                .set_body_string(openai_error_body()),
        )
        .expect(1)
        .mount(&server)
        .await;
    let provider = provider_for(&server);

    let Err(error) = provider.stream(text_request()).await else {
        panic!("HTTP 401 should fail before yielding stream");
    };

    assert!(matches!(error, ProviderError::Http { status: 401, .. }));
    assert!(error.message().contains("fixture error"));
    assert!(error.message().contains("model_not_found"));
    assert!(!error.message().contains(API_KEY));
    assert!(!error.to_string().contains(API_KEY));
    assert!(!serde_json::to_string(&error).unwrap().contains(API_KEY));
}

#[tokio::test]
async fn http_error_redacts_secret_echoed_by_provider_body() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/responses"))
        .and(header_exists("authorization"))
        .respond_with(
            ResponseTemplate::new(401)
                .insert_header("content-type", "application/json")
                .set_body_string(secret_echo_error_body()),
        )
        .expect(1)
        .mount(&server)
        .await;
    let provider = provider_for(&server);

    let Err(error) = provider.stream(text_request()).await else {
        panic!("HTTP 401 should fail before yielding stream");
    };

    assert!(matches!(error, ProviderError::Http { status: 401, .. }));
    assert!(error.message().contains("[REDACTED]"));
    assert!(!error.message().contains(API_KEY));
    assert!(!error.to_string().contains(API_KEY));
    assert!(!serde_json::to_string(&error).unwrap().contains(API_KEY));
}

#[tokio::test]
async fn transport_error_maps_to_typed_error_without_secret() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        if let Ok((stream, _)) = listener.accept() {
            drop(stream);
        }
    });
    let provider = OpenAiProvider::with_client(
        reqwest::Client::builder().no_proxy().build().unwrap(),
        OpenAiAuth {
            api_key: SecretString::new(API_KEY),
            base_url: Some(Url::parse(&format!("http://{addr}/v1")).unwrap()),
        },
    );

    let Err(error) = provider.stream(text_request()).await else {
        panic!("connection failure should map to transport error");
    };

    assert!(
        matches!(error, ProviderError::Transport { .. }),
        "expected transport error, got {error:?}"
    );
    assert!(!error.message().contains(API_KEY));
    assert!(!error.to_string().contains(API_KEY));
    assert!(!serde_json::to_string(&error).unwrap().contains(API_KEY));
}

#[tokio::test]
async fn malformed_sse_response_yields_malformed_stream_error() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/responses"))
        .and(header_exists("authorization"))
        .respond_with(sse_response(
            "event: response.output_text.delta\ndata: {not-json}\n\n",
        ))
        .expect(1)
        .mount(&server)
        .await;
    let provider = provider_for(&server);

    let mut stream = provider.stream(text_request()).await.unwrap();
    let error = stream
        .next()
        .await
        .expect("malformed stream should yield one error")
        .expect_err("malformed stream item should be an error");

    assert!(matches!(error, ProviderError::MalformedStream { .. }));
    assert!(!error.message().contains(API_KEY));
    assert!(!error.to_string().contains(API_KEY));
}

#[tokio::test]
async fn clean_eof_after_text_delta_yields_malformed_stream_error() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/responses"))
        .and(header_exists("authorization"))
        .respond_with(sse_response(concat!(
            "event: response.output_text.delta\n",
            "data: {\"type\":\"response.output_text.delta\",\"delta\":\"orphan\"}\n\n",
        )))
        .expect(1)
        .mount(&server)
        .await;
    let provider = provider_for(&server);

    let mut stream = provider.stream(text_request()).await.unwrap();

    assert_eq!(
        stream
            .next()
            .await
            .expect("text delta should be yielded before EOF")
            .unwrap(),
        AiStreamEvent::TextDelta {
            text: "orphan".into(),
        },
    );
    let error = stream
        .next()
        .await
        .expect("missing terminal event should yield one error")
        .expect_err("stream item should be an error");

    assert!(matches!(error, ProviderError::MalformedStream { .. }));
}

#[tokio::test]
async fn sse_error_event_yields_provider_error() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/responses"))
        .and(header_exists("authorization"))
        .respond_with(sse_response(concat!(
            "event: error\n",
            "data: {\"type\":\"error\",\"message\":\"quota exhausted\"}\n\n",
        )))
        .expect(1)
        .mount(&server)
        .await;
    let provider = provider_for(&server);

    let mut stream = provider.stream(text_request()).await.unwrap();
    let error = stream
        .next()
        .await
        .expect("provider error should yield one error")
        .expect_err("stream item should be an error");

    assert!(matches!(error, ProviderError::Provider { .. }));
    assert!(error.message().contains("quota exhausted"));
    assert!(!error.message().contains(API_KEY));
}

#[tokio::test]
async fn response_incomplete_stream_yields_length_stop() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/responses"))
        .and(header_exists("authorization"))
        .respond_with(sse_response(incomplete_stream()))
        .expect(1)
        .mount(&server)
        .await;
    let provider = provider_for(&server);

    let events = collect_events(provider.stream(text_request()).await.unwrap()).await;

    assert_eq!(
        events,
        vec![
            AiStreamEvent::Usage {
                usage: pi_ai_types::usage::Usage {
                    input: 3,
                    output: 7,
                    cache_read: 2,
                    cache_write: 0,
                    total_tokens: 12,
                    cost: pi_ai_types::usage::UsageCost {
                        input: 0.0,
                        output: 0.0,
                        cache_read: 0.0,
                        cache_write: 0.0,
                        total: 0.0,
                    },
                },
            },
            AiStreamEvent::Stop {
                reason: StopReason::Length,
            },
        ]
    );
}

#[tokio::test]
async fn sse_error_redacts_secret_echoed_by_provider_body() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/responses"))
        .and(header_exists("authorization"))
        .respond_with(sse_response(concat!(
            "event: error\n",
            "data: {\"type\":\"error\",",
            "\"message\":\"authorization: Bearer sk-test-secret-task-10\"}\n\n",
        )))
        .expect(1)
        .mount(&server)
        .await;
    let provider = provider_for(&server);

    let mut stream = provider.stream(text_request()).await.unwrap();
    let error = stream
        .next()
        .await
        .expect("provider error should yield one error")
        .expect_err("stream item should be an error");

    assert!(matches!(error, ProviderError::Provider { .. }));
    assert!(error.message().contains("[REDACTED]"));
    assert!(!error.message().contains(API_KEY));
    assert!(!error.to_string().contains(API_KEY));
    assert!(!serde_json::to_string(&error).unwrap().contains(API_KEY));
}

fn provider_for(server: &MockServer) -> OpenAiProvider {
    OpenAiProvider::with_client(
        no_proxy_client(),
        OpenAiAuth {
            api_key: SecretString::new(API_KEY),
            base_url: Some(Url::parse(&format!("{}/v1", server.uri())).unwrap()),
        },
    )
}

fn no_proxy_client() -> reqwest::Client {
    reqwest::Client::builder().no_proxy().build().unwrap()
}

fn sse_response(body: &'static str) -> ResponseTemplate {
    ResponseTemplate::new(200)
        .insert_header("content-type", "text/event-stream")
        .set_body_string(body)
}

fn incomplete_stream() -> &'static str {
    concat!(
        "event: response.incomplete\n",
        "data: {\"type\":\"response.incomplete\",",
        "\"response\":{\"id\":\"resp_fixture_incomplete\",\"status\":\"incomplete\",",
        "\"incomplete_details\":{\"reason\":\"max_output_tokens\"},",
        "\"usage\":{\"input_tokens\":5,\"output_tokens\":7,\"total_tokens\":12,",
        "\"input_tokens_details\":{\"cached_tokens\":2}}}}\n\n",
    )
}

fn secret_echo_error_body() -> &'static str {
    concat!(
        "{\"error\":{\"message\":\"authorization: Bearer sk-test-secret-task-10\",",
        "\"type\":\"invalid_request_error\",\"code\":\"secret_echo\"}}",
    )
}

fn text_request() -> ProviderRequest {
    ProviderRequest {
        model: ModelId {
            provider: ProviderId("openai".into()),
            id: "gpt-5".into(),
        },
        system_prompt: None,
        messages: vec![AiMessage::User(UserMessage {
            content: UserContent::Text("hello".into()),
            timestamp: 1,
        })],
        tools: Vec::new(),
        thinking_level: None,
    }
}

async fn collect_events(mut stream: pi_ai_provider::ProviderEventStream) -> Vec<AiStreamEvent> {
    let mut events = Vec::new();
    while let Some(event) = stream.next().await {
        events.push(event.unwrap());
    }
    events
}

fn args_map(entries: impl IntoIterator<Item = (&'static str, Value)>) -> Map<String, Value> {
    entries
        .into_iter()
        .map(|(key, value)| (key.to_owned(), value))
        .collect()
}
