use std::path::Path;

use pi_agent_runtime::RuntimeEvent;
use pi_ai_provider::ProviderError;
use pi_headless::{
    HeadlessError, HeadlessWriter,
    json_output::{
        JsonResult, JsonSession, error_code, write_error, write_event, write_result, write_session,
    },
};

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
fn session_event_and_success_result_are_written_as_jsonl_on_stdout() {
    let mut writer = MemoryWriter::default();

    write_session(
        &mut writer,
        &JsonSession {
            id: "session-1",
            path: Some(Path::new("/tmp/session.jsonl")),
            ephemeral: false,
        },
    )
    .expect("write session envelope");
    write_event(
        &mut writer,
        &RuntimeEvent::AssistantText {
            text: "hello".into(),
        },
    )
    .expect("write event envelope");
    write_result(
        &mut writer,
        &JsonResult {
            success: true,
            session_id: Some("session-1"),
        },
    )
    .expect("write result envelope");

    assert_eq!(
        String::from_utf8(writer.stdout).expect("stdout utf8"),
        "{\"type\":\"session\",\"id\":\"session-1\",\"path\":\"/tmp/session.jsonl\",\"ephemeral\":false}\n\
         {\"type\":\"event\",\"event\":{\"type\":\"assistant_text\",\"text\":\"hello\"}}\n\
         {\"type\":\"result\",\"success\":true,\"sessionId\":\"session-1\"}\n"
    );
    assert!(writer.stderr.is_empty());
}

#[test]
fn provider_error_is_written_as_jsonl_error_envelope_on_stdout_only() {
    let error = HeadlessError::Provider(ProviderError::MissingAuth {
        message: "missing required environment variable OPENAI_API_KEY".into(),
    });
    let mut writer = MemoryWriter::default();

    write_error(&mut writer, &error).expect("write error envelope");

    assert_eq!(
        String::from_utf8(writer.stdout).expect("stdout utf8"),
        "{\"type\":\"error\",\"message\":\"missing required environment variable OPENAI_API_KEY\",\"code\":\"missing_auth\"}\n"
    );
    assert!(writer.stderr.is_empty());
}

#[test]
fn error_code_mapping_is_deterministic_for_non_provider_errors() {
    assert_eq!(error_code(&HeadlessError::MissingModel), "missing_model");
    assert_eq!(
        error_code(&HeadlessError::InvalidProviderSelection),
        "invalid_provider_selection"
    );
}
