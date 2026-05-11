use futures::StreamExt;
use pi_ai_provider::{ProviderClient, ProviderRequest};
use pi_ai_types::{
    content::UserContent,
    message::{AiMessage, UserMessage},
    model::{ModelId, ProviderId},
    stream::AiStreamEvent,
};
use pi_auth_config::{AuthConfigError, OpenAiAuth, ProcessEnv};
use pi_provider_openai::OpenAiProvider;

// Manual live smoke command:
// OPENAI_API_KEY=... PI_OPENAI_SMOKE_MODEL=... cargo test -p pi-provider-openai --test live_smoke -- --ignored --nocapture
//
// Phase 2 keeps only text live smoke; tool live smoke can be added once the
// provider contract has broader live-test coverage.
#[tokio::test]
#[ignore = "requires OPENAI_API_KEY and PI_OPENAI_SMOKE_MODEL"]
async fn live_openai_text_smoke() {
    let auth = match OpenAiAuth::from_env(&ProcessEnv) {
        Ok(auth) => auth,
        Err(AuthConfigError::MissingEnv {
            name: "OPENAI_API_KEY",
        }) => {
            eprintln!("skipping OpenAI live smoke: OPENAI_API_KEY is not set");
            return;
        }
        Err(error) => panic!("failed to load OpenAI auth config: {error}"),
    };

    let Ok(model) = std::env::var("PI_OPENAI_SMOKE_MODEL") else {
        eprintln!("skipping OpenAI live smoke: PI_OPENAI_SMOKE_MODEL is not set");
        return;
    };

    if model.trim().is_empty() {
        eprintln!("skipping OpenAI live smoke: PI_OPENAI_SMOKE_MODEL is empty");
        return;
    }

    let provider = OpenAiProvider::new(auth);
    let mut stream = match provider.stream(text_request(model)).await {
        Ok(stream) => stream,
        Err(error) => panic!("OpenAI live smoke request failed: {error}"),
    };

    let mut saw_text_delta = false;
    let mut saw_stop = false;

    while let Some(event) = stream.next().await {
        match event {
            Ok(AiStreamEvent::TextDelta { .. }) => saw_text_delta = true,
            Ok(AiStreamEvent::Stop { .. }) => {
                saw_stop = true;
                break;
            }
            Ok(_) => {}
            Err(error) => panic!("OpenAI live smoke stream failed: {error}"),
        }
    }

    assert!(
        saw_text_delta || saw_stop,
        "OpenAI live smoke did not yield a text delta or stop event"
    );
}

fn text_request(model: String) -> ProviderRequest {
    ProviderRequest {
        model: ModelId {
            provider: ProviderId("openai".into()),
            id: model,
        },
        system_prompt: None,
        messages: vec![AiMessage::User(UserMessage {
            content: UserContent::Text("Reply with ok.".into()),
            timestamp: 1,
        })],
        tools: Vec::new(),
        thinking_level: None,
    }
}
