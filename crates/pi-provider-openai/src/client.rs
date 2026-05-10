use async_stream::try_stream;
use async_trait::async_trait;
use futures::StreamExt;
use pi_ai_provider::{ProviderClient, ProviderError, ProviderEventStream, ProviderRequest};
use pi_auth_config::OpenAiAuth;
use serde_json::Value;
use url::Url;

use crate::{
    error::OpenAiError,
    request::{responses_url, to_openai_request},
    sse::ResponsesSseParser,
};

const DEFAULT_OPENAI_BASE_URL: &str = "https://api.openai.com/v1";

pub struct OpenAiProvider {
    client: reqwest::Client,
    auth: OpenAiAuth,
}

impl OpenAiProvider {
    #[must_use]
    pub fn new(auth: OpenAiAuth) -> Self {
        Self::with_client(reqwest::Client::new(), auth)
    }

    #[must_use]
    pub const fn with_client(client: reqwest::Client, auth: OpenAiAuth) -> Self {
        Self { client, auth }
    }

    fn base_url(&self) -> Result<Url, ProviderError> {
        self.auth.base_url.clone().map_or_else(
            || {
                Url::parse(DEFAULT_OPENAI_BASE_URL).map_err(|source| {
                    ProviderError::InvalidRequest {
                        message: format!("invalid default OpenAI base URL: {source}"),
                    }
                })
            },
            Ok,
        )
    }
}

#[async_trait]
impl ProviderClient for OpenAiProvider {
    async fn stream(&self, request: ProviderRequest) -> Result<ProviderEventStream, ProviderError> {
        let body = to_openai_request(&request).map_err(provider_error_from_openai)?;
        let url = responses_url(&self.base_url()?).map_err(provider_error_from_openai)?;
        let response = self
            .client
            .post(url)
            .bearer_auth(self.auth.api_key.as_str())
            .json(&body)
            .send()
            .await
            .map_err(|source| provider_transport_error(&source))?;

        if !response.status().is_success() {
            return Err(provider_http_error(response).await);
        }

        Ok(response_event_stream(response))
    }
}

fn response_event_stream(response: reqwest::Response) -> ProviderEventStream {
    Box::pin(try_stream! {
        let mut parser = ResponsesSseParser::default();
        let mut chunks = response.bytes_stream();

        while let Some(chunk) = chunks.next().await {
            let chunk = chunk.map_err(|source| provider_transport_error(&source))?;
            for event in parser.push_bytes(&chunk)? {
                yield event;
            }
        }

        parser.finish()?;
    })
}

async fn provider_http_error(response: reqwest::Response) -> ProviderError {
    let status = response.status().as_u16();
    let body = response
        .text()
        .await
        .unwrap_or_else(|source| format!("failed to read OpenAI error body: {source}"));

    ProviderError::Http {
        status,
        message: http_error_message(status, &body),
    }
}

fn http_error_message(status: u16, body: &str) -> String {
    let trimmed_body = body.trim();
    if trimmed_body.is_empty() {
        return format!("OpenAI HTTP error {status}");
    }

    let Ok(value) = serde_json::from_str::<Value>(trimmed_body) else {
        return format!("OpenAI HTTP error {status}: {trimmed_body}");
    };

    let message = value
        .pointer("/error/message")
        .or_else(|| value.get("message"))
        .and_then(Value::as_str);
    let code = value
        .pointer("/error/code")
        .or_else(|| value.get("code"))
        .and_then(Value::as_str);

    match (message, code) {
        (Some(message), Some(code)) if !code.is_empty() => {
            format!("OpenAI HTTP error {status}: {message} (code: {code})")
        }
        (Some(message), _) => format!("OpenAI HTTP error {status}: {message}"),
        _ => format!("OpenAI HTTP error {status}: {trimmed_body}"),
    }
}

fn provider_transport_error(source: &reqwest::Error) -> ProviderError {
    ProviderError::Transport {
        message: format!("OpenAI transport error: {source}"),
    }
}

fn provider_error_from_openai(error: OpenAiError) -> ProviderError {
    match error {
        OpenAiError::InvalidRequest { message } | OpenAiError::InvalidUrl { message } => {
            ProviderError::InvalidRequest { message }
        }
        OpenAiError::Serialization { source } => ProviderError::InvalidRequest {
            message: format!("failed to serialize OpenAI request: {source}"),
        },
    }
}
