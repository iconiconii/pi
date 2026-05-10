use std::collections::HashMap;

use pi_ai_provider::ProviderError;
use pi_ai_types::{
    stream::{AiStreamEvent, StopReason},
    tool::ToolCall,
    usage::{Usage, UsageCost},
};
use serde_json::{Map, Value};

/// Parses a complete `OpenAI` Responses SSE payload into provider stream events.
///
/// # Errors
///
/// Returns [`ProviderError::MalformedStream`] when an SSE frame, JSON event, function call
/// argument payload, or stream ending cannot be parsed or validated. Returns
/// [`ProviderError::Provider`] when the provider emits a failure event.
pub fn parse_sse_events(input: &str) -> Result<Vec<AiStreamEvent>, ProviderError> {
    let mut parser = ResponsesSseParser::default();
    let events = parser.push_str(input)?;
    parser.finish()?;
    Ok(events)
}

#[derive(Debug, Default)]
pub struct ResponsesSseParser {
    buffer: Vec<u8>,
    tool_calls: HashMap<String, PartialToolCall>,
    current_tool_call_key: Option<String>,
    emitted_tool_call: bool,
    terminal_stop_seen: bool,
}

impl ResponsesSseParser {
    /// Pushes an SSE byte chunk and returns complete events parsed from newly completed frames.
    ///
    /// # Errors
    ///
    /// Returns [`ProviderError::MalformedStream`] when a completed frame contains malformed JSON,
    /// invalid UTF-8, invalid SSE syntax, or invalid `OpenAI` Responses event payloads. Returns
    /// [`ProviderError::Provider`] when the provider emits a failure event.
    pub fn push_bytes(&mut self, input: &[u8]) -> Result<Vec<AiStreamEvent>, ProviderError> {
        self.buffer.extend_from_slice(input);
        let mut events = Vec::new();

        while let Some((index, delimiter_len)) = find_frame_delimiter(&self.buffer) {
            let frame_bytes = self.buffer[..index].to_vec();
            self.buffer.drain(..index + delimiter_len);
            let frame = std::str::from_utf8(&frame_bytes).map_err(|source| {
                malformed_stream(format!("OpenAI SSE frame is not valid UTF-8: {source}"))
            })?;

            let Some(frame) = parse_frame(frame)? else {
                continue;
            };

            if frame.data.trim() == "[DONE]" {
                continue;
            }

            let value = serde_json::from_str::<Value>(&frame.data).map_err(|source| {
                malformed_stream(format!("failed to parse OpenAI SSE JSON: {source}"))
            })?;
            let event_name = frame
                .event
                .as_deref()
                .or_else(|| value.get("type").and_then(Value::as_str))
                .ok_or_else(|| malformed_stream("OpenAI SSE frame missing event type"))?;

            self.handle_event(event_name, &value, &mut events)?;
        }

        Ok(events)
    }

    /// Pushes an SSE text chunk and returns complete events parsed from newly completed frames.
    ///
    /// # Errors
    ///
    /// Returns [`ProviderError::MalformedStream`] when a completed frame contains malformed JSON,
    /// invalid SSE syntax, or invalid `OpenAI` Responses event payloads. Returns
    /// [`ProviderError::Provider`] when the provider emits a failure event.
    pub fn push_str(&mut self, input: &str) -> Result<Vec<AiStreamEvent>, ProviderError> {
        self.push_bytes(input.as_bytes())
    }

    /// Validates that the stream ended after a terminal event and has no pending state.
    ///
    /// # Errors
    ///
    /// Returns [`ProviderError::MalformedStream`] when the stream ends with an incomplete frame,
    /// pending function call, or no terminal event.
    pub fn finish(&self) -> Result<(), ProviderError> {
        if !self.buffer.iter().all(u8::is_ascii_whitespace) {
            return Err(malformed_stream("OpenAI SSE stream ended mid-frame"));
        }

        if !self.tool_calls.is_empty() {
            return Err(malformed_stream(
                "OpenAI SSE stream ended with incomplete function call",
            ));
        }

        if !self.terminal_stop_seen {
            return Err(malformed_stream(
                "OpenAI SSE stream ended before a terminal response event",
            ));
        }

        Ok(())
    }

    fn handle_event(
        &mut self,
        event_name: &str,
        value: &Value,
        events: &mut Vec<AiStreamEvent>,
    ) -> Result<(), ProviderError> {
        match event_name {
            "response.output_text.delta" | "response.refusal.delta" => {
                let delta = required_string(value, "delta")?;
                events.push(AiStreamEvent::TextDelta {
                    text: delta.to_owned(),
                });
            }
            "response.reasoning_text.delta" | "response.reasoning_summary_text.delta" => {
                let delta = required_string(value, "delta")?;
                events.push(AiStreamEvent::ThinkingDelta {
                    text: delta.to_owned(),
                });
            }
            "response.output_item.added" if item_type(value) == Some("function_call") => {
                let tool_call = PartialToolCall::from_item(value)?;
                self.current_tool_call_key = Some(tool_call.key.clone());
                self.tool_calls.insert(tool_call.key.clone(), tool_call);
            }
            "response.function_call_arguments.delta" => {
                let delta = required_string(value, "delta")?;
                let key = self.tool_call_key(value)?;
                let tool_call = self.tool_calls.get_mut(&key).ok_or_else(|| {
                    malformed_stream(
                        "function call argument delta arrived before function call item",
                    )
                })?;
                tool_call.arguments.push_str(delta);
            }
            "response.function_call_arguments.done" => {
                let arguments = required_string(value, "arguments")?;
                let key = self.tool_call_key(value)?;
                let tool_call = self.tool_calls.get_mut(&key).ok_or_else(|| {
                    malformed_stream("function call arguments finished before function call item")
                })?;
                arguments.clone_into(&mut tool_call.arguments);
            }
            "response.output_item.done" if item_type(value) == Some("function_call") => {
                let tool_call = self.complete_tool_call(value)?;
                self.emitted_tool_call = true;
                events.push(AiStreamEvent::ToolCall(tool_call));
            }
            "response.completed" | "response.incomplete" => {
                self.terminal_stop_seen = true;
                if let Some(usage) = value.pointer("/response/usage") {
                    events.push(AiStreamEvent::Usage {
                        usage: parse_usage(usage),
                    });
                }
                events.push(AiStreamEvent::Stop {
                    reason: self.stop_reason(event_name, value),
                });
            }
            "error" | "response.failed" => {
                return Err(provider_error(provider_error_message(value)));
            }
            _ => {}
        }

        Ok(())
    }

    fn complete_tool_call(&mut self, value: &Value) -> Result<ToolCall, ProviderError> {
        let item = value
            .get("item")
            .ok_or_else(|| malformed_stream("function call done event missing item"))?;
        let item_partial = PartialToolCall::from_item(value)?;
        let partial = self
            .tool_calls
            .remove(&item_partial.key)
            .unwrap_or_else(|| item_partial.clone());
        let arguments = if partial.arguments.is_empty() {
            required_string(item, "arguments")?
        } else {
            partial.arguments.as_str()
        };

        Ok(ToolCall {
            id: partial.id,
            name: partial.name,
            arguments: parse_arguments(arguments)?,
            thought_signature: None,
        })
    }

    fn stop_reason(&self, event_name: &str, value: &Value) -> StopReason {
        if event_name == "response.incomplete" {
            return StopReason::Length;
        }

        let reason = match value.pointer("/response/status").and_then(Value::as_str) {
            Some("incomplete") => StopReason::Length,
            Some("failed" | "cancelled") => StopReason::Error,
            _ => StopReason::Stop,
        };

        if self.emitted_tool_call && reason == StopReason::Stop {
            StopReason::ToolUse
        } else {
            reason
        }
    }

    fn tool_call_key(&self, value: &Value) -> Result<String, ProviderError> {
        value
            .get("item_id")
            .or_else(|| value.get("output_index"))
            .or_else(|| value.get("item_index"))
            .map(|value| match value {
                Value::String(value) => value.clone(),
                Value::Number(value) => value.to_string(),
                _ => String::new(),
            })
            .filter(|value| !value.is_empty())
            .or_else(|| self.current_tool_call_key.clone())
            .ok_or_else(|| malformed_stream("function call argument event missing item id"))
    }
}

fn find_frame_delimiter(input: &[u8]) -> Option<(usize, usize)> {
    let lf = input.windows(2).position(|window| window == b"\n\n");
    let crlf = input.windows(4).position(|window| window == b"\r\n\r\n");

    match (lf, crlf) {
        (Some(lf), Some(crlf)) if crlf < lf => Some((crlf, 4)),
        (Some(lf), _) => Some((lf, 2)),
        (None, Some(crlf)) => Some((crlf, 4)),
        (None, None) => None,
    }
}

#[derive(Debug)]
struct SseFrame {
    event: Option<String>,
    data: String,
}

#[derive(Debug, Clone)]
struct PartialToolCall {
    key: String,
    id: String,
    name: String,
    arguments: String,
}

impl PartialToolCall {
    fn from_item(value: &Value) -> Result<Self, ProviderError> {
        let item = value
            .get("item")
            .ok_or_else(|| malformed_stream("function call item event missing item"))?;
        let call_id = required_string(item, "call_id")?;
        let item_id = required_string(item, "id")?;
        let name = required_string(item, "name")?;
        let arguments = item
            .get("arguments")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();

        Ok(Self {
            key: item_id.to_owned(),
            id: format!("{call_id}|{item_id}"),
            name: name.to_owned(),
            arguments,
        })
    }
}

fn parse_frame(frame: &str) -> Result<Option<SseFrame>, ProviderError> {
    let mut event = None;
    let mut data_lines = Vec::new();

    for line in frame.lines() {
        let line = line.trim_end();
        if line.is_empty() || line.starts_with(':') {
            continue;
        }

        let (field, value) = line
            .split_once(':')
            .ok_or_else(|| malformed_stream(format!("malformed SSE line: {line}")))?;
        let value = value.strip_prefix(' ').unwrap_or(value);

        match field {
            "event" => event = Some(value.to_owned()),
            "data" => data_lines.push(value.to_owned()),
            _ => {}
        }
    }

    if event.is_none() && data_lines.is_empty() {
        return Ok(None);
    }

    Ok(Some(SseFrame {
        event,
        data: data_lines.join("\n"),
    }))
}

fn item_type(value: &Value) -> Option<&str> {
    value.pointer("/item/type").and_then(Value::as_str)
}

fn required_string<'a>(value: &'a Value, field: &str) -> Result<&'a str, ProviderError> {
    value
        .get(field)
        .and_then(Value::as_str)
        .ok_or_else(|| malformed_stream(format!("OpenAI SSE frame missing string field `{field}`")))
}

fn parse_arguments(arguments: &str) -> Result<Map<String, Value>, ProviderError> {
    let value = serde_json::from_str::<Value>(arguments).map_err(|source| {
        malformed_stream(format!("failed to parse function call arguments: {source}"))
    })?;

    value
        .as_object()
        .cloned()
        .ok_or_else(|| malformed_stream("function call arguments must be a JSON object"))
}

fn parse_usage(value: &Value) -> Usage {
    let input_tokens = value
        .get("input_tokens")
        .and_then(Value::as_u64)
        .unwrap_or_default();
    let cache_read = value
        .pointer("/input_tokens_details/cached_tokens")
        .and_then(Value::as_u64)
        .unwrap_or_default();

    Usage {
        input: input_tokens.saturating_sub(cache_read),
        output: value
            .get("output_tokens")
            .and_then(Value::as_u64)
            .unwrap_or_default(),
        cache_read,
        cache_write: 0,
        total_tokens: value
            .get("total_tokens")
            .and_then(Value::as_u64)
            .unwrap_or_default(),
        cost: UsageCost {
            input: 0.0,
            output: 0.0,
            cache_read: 0.0,
            cache_write: 0.0,
            total: 0.0,
        },
    }
}

fn provider_error_message(value: &Value) -> String {
    value
        .get("message")
        .or_else(|| value.pointer("/error/message"))
        .or_else(|| value.pointer("/response/error/message"))
        .and_then(Value::as_str)
        .unwrap_or("OpenAI stream returned an error event")
        .to_owned()
}

fn provider_error(message: impl Into<String>) -> ProviderError {
    ProviderError::Provider {
        message: message.into(),
    }
}

fn malformed_stream(message: impl Into<String>) -> ProviderError {
    ProviderError::MalformedStream {
        message: message.into(),
    }
}
