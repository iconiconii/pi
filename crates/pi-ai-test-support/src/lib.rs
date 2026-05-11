#![forbid(unsafe_code)]
#![allow(clippy::module_name_repetitions)]

pub mod fake_provider;
pub mod mock_openai;
pub mod openai_fixtures;

pub use fake_provider::{EchoProvider, FakeProvider, FakeStep};
pub use openai_fixtures::{
    openai_error_body, openai_text_stream, openai_tool_call_stream, openai_usage_stream,
};
