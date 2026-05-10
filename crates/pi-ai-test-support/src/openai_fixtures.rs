#[must_use]
pub const fn openai_text_stream() -> &'static str {
    concat!(
        "event: response.output_item.added\n",
        "data: {\"type\":\"response.output_item.added\",",
        "\"item\":{\"id\":\"msg_fixture\",\"type\":\"message\",\"content\":[]}}\n\n",
        "event: response.content_part.added\n",
        "data: {\"type\":\"response.content_part.added\",",
        "\"part\":{\"type\":\"output_text\",\"text\":\"\"}}\n\n",
        "event: response.output_text.delta\n",
        "data: {\"type\":\"response.output_text.delta\",\"delta\":\"Hello \"}\n\n",
        "event: response.output_text.delta\n",
        "data: {\"type\":\"response.output_text.delta\",\"delta\":\"from fixture\"}\n\n",
        "event: response.completed\n",
        "data: {\"type\":\"response.completed\",",
        "\"response\":{\"id\":\"resp_fixture_text\",\"status\":\"completed\"}}\n\n",
        "data: [DONE]\n\n",
    )
}

#[must_use]
pub const fn openai_tool_call_stream() -> &'static str {
    concat!(
        "event: response.output_item.added\n",
        "data: {\"type\":\"response.output_item.added\",",
        "\"item\":{\"id\":\"fc_fixture\",\"type\":\"function_call\",",
        "\"call_id\":\"call_fixture\",\"name\":\"read_file\",\"arguments\":\"\"}}\n\n",
        "event: response.function_call_arguments.delta\n",
        "data: {\"type\":\"response.function_call_arguments.delta\",",
        "\"delta\":\"{\\\"path\\\":\"}\n\n",
        "event: response.function_call_arguments.delta\n",
        "data: {\"type\":\"response.function_call_arguments.delta\",",
        "\"delta\":\"\\\"README.md\\\"}\"}\n\n",
        "event: response.function_call_arguments.done\n",
        "data: {\"type\":\"response.function_call_arguments.done\",",
        "\"arguments\":\"{\\\"path\\\":\\\"README.md\\\"}\"}\n\n",
        "event: response.output_item.done\n",
        "data: {\"type\":\"response.output_item.done\",",
        "\"item\":{\"id\":\"fc_fixture\",\"type\":\"function_call\",",
        "\"call_id\":\"call_fixture\",\"name\":\"read_file\",",
        "\"arguments\":\"{\\\"path\\\":\\\"README.md\\\"}\"}}\n\n",
        "event: response.completed\n",
        "data: {\"type\":\"response.completed\",",
        "\"response\":{\"id\":\"resp_fixture_tool\",\"status\":\"completed\"}}\n\n",
        "data: [DONE]\n\n",
    )
}

#[must_use]
pub const fn openai_usage_stream() -> &'static str {
    concat!(
        "event: response.completed\n",
        "data: {\"type\":\"response.completed\",",
        "\"response\":{\"id\":\"resp_fixture_usage\",\"status\":\"completed\",",
        "\"usage\":{\"input_tokens\":5,\"output_tokens\":7,\"total_tokens\":12,",
        "\"input_tokens_details\":{\"cached_tokens\":2}}}}\n\n",
        "data: [DONE]\n\n",
    )
}

#[must_use]
pub const fn openai_error_body() -> &'static str {
    concat!(
        "{\"error\":{\"message\":\"fixture error\",\"type\":\"invalid_request_error\",",
        "\"param\":\"model\",\"code\":\"model_not_found\"}}",
    )
}
