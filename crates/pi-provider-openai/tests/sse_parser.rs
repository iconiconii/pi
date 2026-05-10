use pi_ai_provider::ProviderError;
use pi_ai_test_support::{openai_text_stream, openai_tool_call_stream, openai_usage_stream};
use pi_ai_types::{
    stream::{AiStreamEvent, StopReason},
    usage::{Usage, UsageCost},
};
use pi_provider_openai::sse::{ResponsesSseParser, parse_sse_events};
use serde_json::{Map, Value, json};

const COMPLETED_FRAME: &str = concat!(
    "event: response.completed\n",
    "data: {\"type\":\"response.completed\",",
    "\"response\":{\"id\":\"resp_fixture_complete\",\"status\":\"completed\"}}\n\n",
);

const COMPLETED_FRAME_CRLF: &str = concat!(
    "event: response.completed\r\n",
    "data: {\"type\":\"response.completed\",",
    "\"response\":{\"id\":\"resp_fixture_complete\",\"status\":\"completed\"}}\r\n\r\n",
);

#[test]
fn parses_text_delta_from_responses_stream() -> Result<(), ProviderError> {
    let events = parse_sse_events(openai_text_stream())?;

    assert_eq!(
        events.first(),
        Some(&AiStreamEvent::TextDelta {
            text: "Hello ".into()
        })
    );
    Ok(())
}

#[test]
fn parses_multiple_text_deltas_in_order() -> Result<(), ProviderError> {
    let events = parse_sse_events(openai_text_stream())?;
    let deltas = events
        .iter()
        .filter_map(|event| match event {
            AiStreamEvent::TextDelta { text } => Some(text.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>();

    assert_eq!(deltas, ["Hello ", "from fixture"]);
    Ok(())
}

#[test]
fn parses_tool_call_argument_chunks_into_tool_call() -> Result<(), ProviderError> {
    let events = parse_sse_events(openai_tool_call_stream())?;

    assert_eq!(
        events,
        vec![
            AiStreamEvent::ToolCall(pi_ai_types::tool::ToolCall {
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
    Ok(())
}

#[test]
fn parses_completed_response_as_stop_event() -> Result<(), ProviderError> {
    let events = parse_sse_events(openai_text_stream())?;

    assert_eq!(
        events.last(),
        Some(&AiStreamEvent::Stop {
            reason: StopReason::Stop,
        })
    );
    Ok(())
}

#[test]
fn parses_completed_response_usage() -> Result<(), ProviderError> {
    let events = parse_sse_events(openai_usage_stream())?;

    assert_eq!(
        events,
        vec![
            AiStreamEvent::Usage {
                usage: Usage {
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
                },
            },
            AiStreamEvent::Stop {
                reason: StopReason::Stop,
            },
        ]
    );
    Ok(())
}

#[test]
fn parses_incomplete_response_as_length_stop_with_usage() -> Result<(), ProviderError> {
    let events = parse_sse_events(concat!(
        "event: response.incomplete\n",
        "data: {\"type\":\"response.incomplete\",",
        "\"response\":{\"id\":\"resp_fixture_incomplete\",\"status\":\"incomplete\",",
        "\"incomplete_details\":{\"reason\":\"max_output_tokens\"},",
        "\"usage\":{\"input_tokens\":5,\"output_tokens\":7,\"total_tokens\":12,",
        "\"input_tokens_details\":{\"cached_tokens\":2}}}}\n\n",
    ))?;

    assert_eq!(
        events,
        vec![
            AiStreamEvent::Usage {
                usage: Usage {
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
                },
            },
            AiStreamEvent::Stop {
                reason: StopReason::Length,
            },
        ]
    );
    Ok(())
}

#[test]
fn done_frame_does_not_emit_event() -> Result<(), ProviderError> {
    let mut parser = ResponsesSseParser::default();

    assert_eq!(
        parser.push_str(COMPLETED_FRAME)?,
        vec![AiStreamEvent::Stop {
            reason: StopReason::Stop,
        }]
    );
    assert!(parser.push_str("data: [DONE]\n\n")?.is_empty());
    parser.finish()?;
    Ok(())
}

#[test]
fn incremental_parser_buffers_incomplete_frames() -> Result<(), ProviderError> {
    let mut parser = ResponsesSseParser::default();

    assert!(
        parser
            .push_str("event: response.output_text.delta\n")
            .unwrap()
            .is_empty()
    );
    assert!(
        parser
            .push_str("data: {\"type\":\"response.output_text.delta\",")
            .unwrap()
            .is_empty()
    );
    let events = parser.push_str("\"delta\":\"chunked\"}\n\n")?;

    assert_eq!(
        events,
        vec![AiStreamEvent::TextDelta {
            text: "chunked".into(),
        }]
    );
    assert_eq!(
        parser.push_str(COMPLETED_FRAME)?,
        vec![AiStreamEvent::Stop {
            reason: StopReason::Stop,
        }]
    );
    parser.finish()?;
    Ok(())
}

#[test]
fn parser_handles_comments_multiline_data_and_crlf() -> Result<(), ProviderError> {
    let payload = concat!(
        ": keepalive\r\n",
        "event: response.output_text.delta\r\n",
        "data: {\"type\":\"response.output_text.delta\",\r\n",
        "data: \"delta\":\"multi\"}\r\n\r\n",
        "event: response.completed\r\n",
        "data: {\"type\":\"response.completed\",\r\n",
        "data: \"response\":{\"id\":\"resp_fixture_complete\",\"status\":\"completed\"}}\r\n\r\n",
    );

    let events = parse_sse_events(payload)?;

    assert_eq!(
        events,
        vec![
            AiStreamEvent::TextDelta {
                text: "multi".into(),
            },
            AiStreamEvent::Stop {
                reason: StopReason::Stop,
            },
        ]
    );
    Ok(())
}

#[test]
fn incremental_parser_handles_crlf_delimiter_split_across_chunks() -> Result<(), ProviderError> {
    let mut parser = ResponsesSseParser::default();

    assert!(
        parser
            .push_str("event: response.output_text.delta\r")
            .unwrap()
            .is_empty()
    );
    assert!(
        parser
            .push_str("\ndata: {\"type\":\"response.output_text.delta\",\"delta\":\"crlf\"}\r")
            .unwrap()
            .is_empty()
    );
    let events = parser.push_str("\n\r\n")?;

    assert_eq!(
        events,
        vec![AiStreamEvent::TextDelta {
            text: "crlf".into(),
        }]
    );
    assert_eq!(
        parser.push_str(COMPLETED_FRAME_CRLF)?,
        vec![AiStreamEvent::Stop {
            reason: StopReason::Stop,
        }]
    );
    parser.finish()?;
    Ok(())
}

#[test]
fn incremental_parser_handles_utf8_scalar_split_across_byte_chunks() -> Result<(), ProviderError> {
    let mut parser = ResponsesSseParser::default();
    let payload = concat!(
        "event: response.output_text.delta\n",
        "data: {\"type\":\"response.output_text.delta\",\"delta\":\"hé\"}\n\n",
    )
    .as_bytes();
    let split = payload
        .iter()
        .position(|byte| *byte == 0xc3)
        .expect("fixture should contain a multibyte scalar")
        + 1;

    assert!(parser.push_bytes(&payload[..split])?.is_empty());
    let events = parser.push_bytes(&payload[split..])?;

    assert_eq!(events, vec![AiStreamEvent::TextDelta { text: "hé".into() }]);
    assert_eq!(
        parser.push_str(COMPLETED_FRAME)?,
        vec![AiStreamEvent::Stop {
            reason: StopReason::Stop,
        }]
    );
    parser.finish()?;
    Ok(())
}

#[test]
fn finish_errors_on_incomplete_trailing_frame() {
    let mut parser = ResponsesSseParser::default();

    assert!(
        parser
            .push_str("event: response.output_text.delta\n")
            .unwrap()
            .is_empty()
    );

    let error = parser
        .finish()
        .expect_err("partial frame should fail on finish");

    assert!(matches!(error, ProviderError::MalformedStream { .. }));
}

#[test]
fn finish_errors_when_stream_ends_without_terminal_stop() {
    let error = parse_sse_events(concat!(
        "event: response.output_text.delta\n",
        "data: {\"type\":\"response.output_text.delta\",\"delta\":\"orphan\"}\n\n",
    ))
    .expect_err("clean EOF without response.completed should fail");

    assert!(matches!(error, ProviderError::MalformedStream { .. }));
}

#[test]
fn finish_errors_when_function_call_item_never_completes() {
    let error = parse_sse_events(concat!(
        "event: response.output_item.added\n",
        "data: {\"type\":\"response.output_item.added\",",
        "\"item\":{\"id\":\"fc_pending\",\"type\":\"function_call\",",
        "\"call_id\":\"call_pending\",\"name\":\"read_file\",\"arguments\":\"\"}}\n\n",
        "event: response.function_call_arguments.delta\n",
        "data: {\"type\":\"response.function_call_arguments.delta\",",
        "\"item_id\":\"fc_pending\",\"delta\":\"{\\\"path\\\":\\\"README.md\\\"}\"}\n\n",
        "event: response.completed\n",
        "data: {\"type\":\"response.completed\",",
        "\"response\":{\"id\":\"resp_fixture_pending\",\"status\":\"completed\"}}\n\n",
    ))
    .expect_err("pending function call should fail at EOF");

    assert!(matches!(error, ProviderError::MalformedStream { .. }));
}

#[test]
fn response_failed_event_returns_provider_error() {
    let error = parse_sse_events(concat!(
        "event: response.failed\n",
        "data: {\"type\":\"response.failed\",",
        "\"response\":{\"status\":\"failed\",",
        "\"error\":{\"message\":\"quota exhausted\"}}}\n\n",
    ))
    .expect_err("provider failure event should fail");

    assert!(matches!(error, ProviderError::Provider { .. }));
    assert!(error.message().contains("quota exhausted"));
}

#[test]
fn provider_error_message_redacts_secret_echoed_by_sse_error() {
    let error = parse_sse_events(concat!(
        "event: error\n",
        "data: {\"type\":\"error\",",
        "\"message\":\"authorization: Bearer sk-sse-secret\"}\n\n",
    ))
    .expect_err("provider failure event should fail");

    assert!(matches!(error, ProviderError::Provider { .. }));
    assert!(error.message().contains("[REDACTED]"));
    assert!(!error.message().contains("sk-sse-secret"));
    assert!(!error.to_string().contains("sk-sse-secret"));
    assert!(
        !serde_json::to_string(&error)
            .unwrap()
            .contains("sk-sse-secret")
    );
}

#[test]
fn parser_keeps_multiple_tool_call_buffers_separate() -> Result<(), ProviderError> {
    let payload = [
        concat!(
            "event: response.output_item.added\n",
            "data: {\"type\":\"response.output_item.added\",\"item\":{\"type\":\"function_call\",\"id\":\"fc_a\",\"call_id\":\"call_a\",\"name\":\"read_file\",\"arguments\":\"\"}}\n\n",
            "event: response.output_item.added\n",
            "data: {\"type\":\"response.output_item.added\",\"item\":{\"type\":\"function_call\",\"id\":\"fc_b\",\"call_id\":\"call_b\",\"name\":\"write_file\",\"arguments\":\"\"}}\n\n",
            "event: response.function_call_arguments.delta\n",
            "data: {\"type\":\"response.function_call_arguments.delta\",\"item_id\":\"fc_a\",\"delta\":\"{\\\"path\\\":\\\"README.md\\\"}\"}\n\n",
            "event: response.function_call_arguments.delta\n",
            "data: {\"type\":\"response.function_call_arguments.delta\",\"item_id\":\"fc_b\",\"delta\":\"{\\\"path\\\":\\\"notes.md\\\"}\"}\n\n",
            "event: response.output_item.done\n",
            "data: {\"type\":\"response.output_item.done\",\"item\":{\"type\":\"function_call\",\"id\":\"fc_a\",\"call_id\":\"call_a\",\"name\":\"read_file\",\"arguments\":\"{\\\"path\\\":\\\"README.md\\\"}\"}}\n\n",
            "event: response.output_item.done\n",
            "data: {\"type\":\"response.output_item.done\",\"item\":{\"type\":\"function_call\",\"id\":\"fc_b\",\"call_id\":\"call_b\",\"name\":\"write_file\",\"arguments\":\"{\\\"path\\\":\\\"notes.md\\\"}\"}}\n\n",
        ),
        COMPLETED_FRAME,
    ]
    .concat();

    let events = parse_sse_events(&payload)?;

    assert_eq!(
        events,
        vec![
            AiStreamEvent::ToolCall(pi_ai_types::tool::ToolCall {
                id: "call_a|fc_a".into(),
                name: "read_file".into(),
                arguments: args_map([("path", json!("README.md"))]),
                thought_signature: None,
            }),
            AiStreamEvent::ToolCall(pi_ai_types::tool::ToolCall {
                id: "call_b|fc_b".into(),
                name: "write_file".into(),
                arguments: args_map([("path", json!("notes.md"))]),
                thought_signature: None,
            }),
            AiStreamEvent::Stop {
                reason: StopReason::ToolUse,
            },
        ]
    );
    Ok(())
}

#[test]
fn malformed_frame_returns_malformed_stream_error() {
    let error = parse_sse_events("event: response.output_text.delta\ndata: {not-json}\n\n")
        .expect_err("malformed JSON should fail");

    assert!(matches!(error, ProviderError::MalformedStream { .. }));
}

fn args_map(entries: impl IntoIterator<Item = (&'static str, Value)>) -> Map<String, Value> {
    entries
        .into_iter()
        .map(|(key, value)| (key.to_owned(), value))
        .collect()
}
