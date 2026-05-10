use pi_ai_test_support::{
    openai_error_body, openai_text_stream, openai_tool_call_stream, openai_usage_stream,
};

#[test]
fn text_stream_fixture_contains_openai_stream_markers() {
    let fixture = openai_text_stream();

    assert!(fixture.contains("data:"));
    assert!(fixture.contains("response.output_text.delta"));
    assert!(fixture.contains("Hello "));
    assert!(fixture.contains("from fixture"));
    assert!(fixture.contains("[DONE]"));
}

#[test]
fn tool_call_stream_fixture_contains_tool_call_markers() {
    let fixture = openai_tool_call_stream();

    assert!(fixture.contains("response.function_call_arguments.delta"));
    assert!(fixture.contains("call_fixture"));
    assert!(fixture.contains("read_file"));
    assert!(fixture.contains("[DONE]"));
}

#[test]
fn usage_stream_fixture_contains_usage_markers() {
    let fixture = openai_usage_stream();

    assert!(fixture.contains("usage"));
    assert!(fixture.contains("input_tokens"));
    assert!(fixture.contains("output_tokens"));
    assert!(fixture.contains("[DONE]"));
}

#[test]
fn error_body_fixture_contains_error_markers() {
    let fixture = openai_error_body();

    assert!(fixture.contains("error"));
    assert!(fixture.contains("fixture error"));
    assert!(fixture.contains("invalid_request_error"));
}
