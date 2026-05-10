use async_trait::async_trait;
use pi_agent_runtime::{AgentRuntime, RuntimeError, RuntimeEvent};
use pi_ai_provider::ProviderError;
use pi_ai_test_support::{openai_text_stream, openai_tool_call_stream, openai_usage_stream};
use pi_ai_types::{
    content::{AssistantContentPart, ToolResultContentPart, UserContent},
    message::AiMessage,
    model::{ModelId, ProviderId},
    stream::StopReason,
    tool::{ToolDefinition, ToolResult},
    usage::{Usage, UsageCost},
};
use pi_auth_config::{OpenAiAuth, SecretString};
use pi_provider_openai::OpenAiProvider;
use pi_session::{SessionEntry, SessionHeader, SessionStore};
use pi_tools::{Tool, ToolContext, ToolError};
use serde_json::{Value, json};
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{header_exists, method, path},
};

const API_KEY: &str = "sk-runtime-openai-mock";

#[tokio::test]
async fn mock_openai_text_response_drives_prompt_flow() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/responses"))
        .and(header_exists("authorization"))
        .respond_with(sse_response(openai_text_stream()))
        .expect(1)
        .mount(&server)
        .await;
    let (mut runtime, _temp_dir) = runtime_for(&server, Vec::new(), "session-runtime-openai-text");

    let events = runtime
        .prompt("hello")
        .await
        .expect("prompt should succeed");

    assert_eq!(
        events,
        vec![
            RuntimeEvent::AssistantText {
                text: "Hello ".into(),
            },
            RuntimeEvent::AssistantText {
                text: "from fixture".into(),
            },
            RuntimeEvent::Stop {
                reason: StopReason::Stop,
            },
        ]
    );

    assert!(matches!(
        &runtime.session().entries()[1],
        SessionEntry::Message(entry)
            if matches!(
                &entry.message,
                AiMessage::User(user)
                    if user.content == UserContent::Text("hello".into())
            )
    ));
    assert!(matches!(
        &runtime.session().entries()[2],
        SessionEntry::Message(entry)
            if matches!(
                &entry.message,
                AiMessage::Assistant(assistant)
                    if assistant.content == vec![AssistantContentPart::Text {
                        text: "Hello from fixture".into(),
                        text_signature: None,
                    }]
                    && assistant.provider == "openai"
                    && assistant.model == "gpt-5"
                    && assistant.stop_reason == StopReason::Stop
            )
    ));

    let requests = received_json_requests(&server).await;
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0]["model"], json!("gpt-5"));
    assert_eq!(requests[0]["input"][0]["role"], json!("user"));
    assert_eq!(
        requests[0]["input"][0]["content"][0]["text"],
        json!("hello")
    );
}

#[tokio::test]
async fn mock_openai_tool_call_drives_tool_continuation() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/responses"))
        .and(header_exists("authorization"))
        .respond_with(sse_response(openai_tool_call_stream()))
        .up_to_n_times(1)
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/responses"))
        .and(header_exists("authorization"))
        .respond_with(sse_response(openai_text_stream()))
        .expect(1)
        .mount(&server)
        .await;
    let (mut runtime, _temp_dir) = runtime_for(
        &server,
        vec![Box::new(ReadFileFixtureTool)],
        "session-runtime-openai-tool",
    );

    let events = runtime
        .prompt("read README")
        .await
        .expect("prompt should succeed");

    assert!(events.iter().any(|event| matches!(
        event,
        RuntimeEvent::ToolCall { call }
            if call.id == "call_fixture|fc_fixture"
                && call.name == "read_file"
                && call.arguments["path"] == json!("README.md")
    )));
    assert!(events.iter().any(|event| matches!(
        event,
        RuntimeEvent::ToolResult { result }
            if result.call_id == "call_fixture|fc_fixture"
                && result.name == "read_file"
                && result.success
                && result.content == "mock file contents"
    )));
    assert!(events.contains(&RuntimeEvent::AssistantText {
        text: "Hello ".into(),
    }));
    assert!(events.contains(&RuntimeEvent::AssistantText {
        text: "from fixture".into(),
    }));

    let messages = runtime
        .session()
        .active_messages()
        .expect("active messages should load");
    assert_eq!(messages.len(), 4);
    assert!(matches!(
        &messages[2],
        AiMessage::ToolResult(result)
            if result.tool_call_id == "call_fixture|fc_fixture"
                && result.tool_name == "read_file"
                && !result.is_error
                && result.content == vec![ToolResultContentPart::Text {
                    text: "mock file contents".into(),
                    text_signature: None,
                }]
    ));

    let requests = received_json_requests(&server).await;
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[0]["tools"][0]["name"], json!("read_file"));
    assert_eq!(requests[1]["input"][1]["type"], json!("function_call"));
    assert_eq!(requests[1]["input"][1]["call_id"], json!("call_fixture"));
    assert_eq!(
        requests[1]["input"][2],
        json!({
            "type": "function_call_output",
            "call_id": "call_fixture",
            "output": "mock file contents"
        })
    );
}

#[tokio::test]
async fn mock_openai_provider_error_returns_runtime_provider_error() {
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
    let (mut runtime, _temp_dir) = runtime_for(&server, Vec::new(), "session-runtime-openai-error");

    let Err(error) = runtime.prompt("hello").await else {
        panic!("provider error should be returned");
    };

    assert!(matches!(
        error,
        RuntimeError::Provider(ProviderError::Http { status: 401, .. })
    ));
    assert!(format!("{error:?}").contains("[REDACTED]"));
    assert!(!format!("{error:?}").contains(API_KEY));
    assert!(error.to_string().contains("[REDACTED]"));
    assert!(!error.to_string().contains(API_KEY));
}

#[tokio::test]
async fn mock_openai_usage_is_persisted_on_assistant_message() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/responses"))
        .and(header_exists("authorization"))
        .respond_with(sse_response(openai_usage_stream()))
        .expect(1)
        .mount(&server)
        .await;
    let (mut runtime, _temp_dir) = runtime_for(&server, Vec::new(), "session-runtime-openai-usage");

    runtime
        .prompt("count tokens")
        .await
        .expect("prompt should succeed");

    assert!(matches!(
        &runtime.session().entries()[2],
        SessionEntry::Message(entry)
            if matches!(
                &entry.message,
                AiMessage::Assistant(assistant)
                    if assistant.usage == Usage {
                        input: 3,
                        output: 7,
                        cache_read: 2,
                        cache_write: 0,
                        total_tokens: 12,
                        cost: UsageCost {
                            input: 0.0,
                            output: 0.0,
                            cache_read: 0.0,
                            cache_write: 0.0,
                            total: 0.0,
                        },
                    }
            )
    ));
}

fn runtime_for(
    server: &MockServer,
    tools: Vec<Box<dyn Tool>>,
    session_id: &'static str,
) -> (AgentRuntime<OpenAiProvider>, tempfile::TempDir) {
    let temp_dir = tempfile::tempdir().expect("temp dir should be created");
    let path = temp_dir.path().join("session.jsonl");
    let session =
        SessionStore::create(&path, session_header(session_id)).expect("session should be created");

    (
        AgentRuntime::with_api(
            provider_for(server),
            session,
            openai_model(),
            tools,
            "openai-responses",
        ),
        temp_dir,
    )
}

fn provider_for(server: &MockServer) -> OpenAiProvider {
    OpenAiProvider::with_client(
        reqwest::Client::builder().no_proxy().build().unwrap(),
        OpenAiAuth {
            api_key: SecretString::new(API_KEY),
            base_url: Some(
                format!("{}/v1", server.uri())
                    .parse()
                    .expect("mock server URI should parse"),
            ),
        },
    )
}

fn openai_model() -> ModelId {
    ModelId {
        provider: ProviderId("openai".into()),
        id: "gpt-5".into(),
    }
}

fn session_header(id: impl Into<String>) -> SessionHeader {
    SessionHeader {
        version: Some(2),
        id: id.into(),
        timestamp: "2026-05-10T00:00:00.000Z".into(),
        cwd: ".".into(),
        parent_session: None,
    }
}

fn sse_response(body: &'static str) -> ResponseTemplate {
    ResponseTemplate::new(200)
        .insert_header("content-type", "text/event-stream")
        .set_body_string(body)
}

fn secret_echo_error_body() -> &'static str {
    concat!(
        "{\"error\":{\"message\":\"authorization: Bearer sk-runtime-openai-mock\",",
        "\"type\":\"invalid_request_error\",\"code\":\"secret_echo\"}}",
    )
}

async fn received_json_requests(server: &MockServer) -> Vec<Value> {
    server
        .received_requests()
        .await
        .expect("request recording should be enabled")
        .into_iter()
        .map(|request| {
            serde_json::from_slice(&request.body).expect("request body should be valid JSON")
        })
        .collect()
}

#[derive(Debug)]
struct ReadFileFixtureTool;

#[async_trait]
impl Tool for ReadFileFixtureTool {
    fn name(&self) -> &'static str {
        "read_file"
    }

    fn definition(&self) -> ToolDefinition {
        ToolDefinition {
            name: self.name().to_owned(),
            description: "Read a fixture file".into(),
            schema: json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string" }
                },
                "required": ["path"]
            }),
        }
    }

    async fn execute(
        &self,
        context: &ToolContext,
        arguments: Value,
    ) -> Result<ToolResult, ToolError> {
        assert_eq!(arguments["path"], json!("README.md"));
        Ok(ToolResult {
            call_id: context
                .tool_call_id
                .clone()
                .expect("tool call id should be present"),
            name: self.name().to_owned(),
            success: true,
            content: "mock file contents".into(),
        })
    }
}
