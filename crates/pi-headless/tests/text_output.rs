use pi_agent_runtime::RuntimeEvent;
use pi_ai_provider::ProviderError;
use pi_ai_types::tool::{ToolCall, ToolResult};
use pi_headless::{
    HeadlessError, HeadlessWriter,
    text_output::{TextOutputStatus, write_error, write_final_assistant_text},
};
use serde_json::Map;

#[derive(Default)]
struct MemoryWriter {
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

impl HeadlessWriter for MemoryWriter {
    fn stdout(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        self.stdout.extend_from_slice(bytes);
        Ok(())
    }

    fn stderr(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        self.stderr.extend_from_slice(bytes);
        Ok(())
    }
}

#[test]
fn final_assistant_text_is_written_to_stdout_only() {
    let events = vec![
        RuntimeEvent::AssistantThinking {
            text: "internal".into(),
        },
        RuntimeEvent::AssistantText {
            text: "hello".into(),
        },
        RuntimeEvent::AssistantText {
            text: " world".into(),
        },
    ];
    let mut writer = MemoryWriter::default();

    let status = write_final_assistant_text(&mut writer, &events).expect("write text output");

    assert_eq!(status, TextOutputStatus::Success);
    assert_eq!(writer.stdout, b"hello world");
    assert!(writer.stderr.is_empty());
}

#[test]
fn provider_error_is_written_to_stderr_only_and_returns_failure() {
    let error = HeadlessError::Provider(ProviderError::MissingAuth {
        message: "missing required environment variable OPENAI_API_KEY".into(),
    });
    let mut writer = MemoryWriter::default();

    let status = write_error(&mut writer, &error).expect("write text error");

    assert_eq!(status, TextOutputStatus::Failure);
    assert!(writer.stdout.is_empty());
    assert_eq!(
        String::from_utf8(writer.stderr).expect("stderr utf8"),
        "missing required environment variable OPENAI_API_KEY\n"
    );
}

#[test]
fn text_before_tool_result_is_not_part_of_final_answer() {
    let events = vec![
        RuntimeEvent::AssistantText {
            text: "checking".into(),
        },
        RuntimeEvent::ToolCall {
            call: ToolCall {
                id: "call-1".into(),
                name: "read_file".into(),
                arguments: Map::new(),
                thought_signature: None,
            },
        },
        RuntimeEvent::ToolResult {
            result: ToolResult {
                call_id: "call-1".into(),
                name: "read_file".into(),
                success: true,
                content: "file contents".into(),
            },
        },
        RuntimeEvent::AssistantText {
            text: "final answer".into(),
        },
    ];
    let mut writer = MemoryWriter::default();

    write_final_assistant_text(&mut writer, &events).expect("write text output");

    assert_eq!(writer.stdout, b"final answer");
    assert!(writer.stderr.is_empty());
}

#[test]
fn json_looking_text_is_not_escaped_or_wrapped_in_text_mode() {
    let events = vec![RuntimeEvent::AssistantText {
        text: r#"{"ok":true,"items":[1,2]}"#.into(),
    }];
    let mut writer = MemoryWriter::default();

    write_final_assistant_text(&mut writer, &events).expect("write text output");

    assert_eq!(writer.stdout, br#"{"ok":true,"items":[1,2]}"#);
    assert!(writer.stderr.is_empty());
}
