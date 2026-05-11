use pi_ai_types::{
    content::{AssistantContentPart, UserContent},
    message::{AiMessage, AssistantMessage, UserMessage},
};
use pi_headless::{
    HeadlessWriter,
    session_control::{
        load_session_details, load_session_export, write_session_export_json,
        write_session_export_text, write_session_export_text_json, write_session_show_json,
    },
};
use pi_session::{MessageEntry, SessionEntry, SessionHeader, SessionStore};

#[derive(Default)]
struct VecHeadlessWriter {
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

impl HeadlessWriter for VecHeadlessWriter {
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
fn show_session_writes_metadata_json() {
    let fixture = SessionFixture::new("session-show");
    fixture.append_user("root", None, "hello");

    let details =
        load_session_details(fixture.dir.path(), "session-show").expect("load session details");
    let mut writer = VecHeadlessWriter::default();
    write_session_show_json(&mut writer, &details).expect("write show JSON");

    let value: serde_json::Value = serde_json::from_slice(&writer.stdout).expect("valid JSON");
    assert_eq!(value["type"], "session");
    assert_eq!(value["session"]["id"], "session-show");
    assert_eq!(value["session"]["messageCount"], 1);
    assert!(writer.stderr.is_empty());
}

#[test]
fn text_export_uses_active_branch_from_last_entry() {
    let fixture = SessionFixture::new("session-export-text");
    fixture.append_user("root", None, "root");
    fixture.append_user("side-branch", Some("root"), "side");
    fixture.append_assistant("active-leaf", Some("root"), "active");

    let export =
        load_session_export(fixture.dir.path(), "session-export-text").expect("load export");
    let mut writer = VecHeadlessWriter::default();
    write_session_export_text(&mut writer, &export).expect("write text export");

    let stdout = String::from_utf8(writer.stdout).expect("UTF-8 stdout");
    assert!(stdout.contains("# Session session-export-text"));
    assert!(stdout.contains("## user\nroot"));
    assert!(stdout.contains("## assistant\nactive"));
    assert!(!stdout.contains("side"));
}

#[test]
fn json_export_preserves_complete_supported_entries() {
    let fixture = SessionFixture::new("session-export-json");
    fixture.append_user("root", None, "root");
    fixture.append_assistant("active-leaf", Some("root"), "active");

    let export =
        load_session_export(fixture.dir.path(), "session-export-json").expect("load export");
    let mut writer = VecHeadlessWriter::default();
    write_session_export_json(&mut writer, &export).expect("write JSON export");

    let value: serde_json::Value = serde_json::from_slice(&writer.stdout).expect("valid JSON");
    assert_eq!(value["type"], "session_export");
    assert_eq!(value["format"], "json");
    assert_eq!(value["session"]["id"], "session-export-json");
    assert_eq!(value["entries"].as_array().unwrap().len(), 2);
    assert_eq!(value["entries"][0]["type"], "message");
}

#[test]
fn json_text_export_wraps_text_payload_with_metadata() {
    let fixture = SessionFixture::new("session-export-text-json");
    fixture.append_user("root", None, "root");
    fixture.append_assistant("active-leaf", Some("root"), "active");

    let export =
        load_session_export(fixture.dir.path(), "session-export-text-json").expect("load export");
    let mut writer = VecHeadlessWriter::default();
    write_session_export_text_json(&mut writer, &export).expect("write JSON text export");

    let value: serde_json::Value = serde_json::from_slice(&writer.stdout).expect("valid JSON");
    assert_eq!(value["type"], "session_export");
    assert_eq!(value["format"], "text");
    assert_eq!(value["session"]["id"], "session-export-text-json");
    assert!(value["content"].as_str().unwrap().contains("## user\nroot"));
    assert!(value["entries"].is_null());
}

#[test]
fn empty_session_export_returns_clear_error() {
    let fixture = SessionFixture::new("session-empty");

    let error = load_session_export(fixture.dir.path(), "session-empty").unwrap_err();

    assert!(error.to_string().contains("empty session"));
}

struct SessionFixture {
    dir: tempfile::TempDir,
    path: std::path::PathBuf,
}

impl SessionFixture {
    fn new(id: &str) -> Self {
        let dir = tempfile::tempdir().expect("create temp dir");
        let path = dir.path().join(format!("{id}.jsonl"));
        SessionStore::create(&path, session_header(id)).expect("create session");
        Self { dir, path }
    }

    fn append_user(&self, id: &str, parent_id: Option<&str>, text: &str) {
        let mut store = SessionStore::open(&self.path).expect("open session");
        store
            .append(SessionEntry::Message(message_entry(
                id,
                parent_id,
                AiMessage::User(UserMessage {
                    content: UserContent::Text(text.into()),
                    timestamp: 123,
                }),
            )))
            .expect("append user message");
    }

    fn append_assistant(&self, id: &str, parent_id: Option<&str>, text: &str) {
        let mut store = SessionStore::open(&self.path).expect("open session");
        store
            .append(SessionEntry::Message(message_entry(
                id,
                parent_id,
                AiMessage::Assistant(AssistantMessage {
                    content: vec![AssistantContentPart::Text {
                        text: text.into(),
                        text_signature: None,
                    }],
                    api: "fake".into(),
                    provider: "fake".into(),
                    model: "fake-model".into(),
                    response_model: None,
                    response_id: None,
                    diagnostics: Vec::new(),
                    usage: pi_ai_types::usage::Usage {
                        input: 1,
                        output: 1,
                        cache_read: 0,
                        cache_write: 0,
                        total_tokens: 2,
                        cost: pi_ai_types::usage::UsageCost {
                            input: 0.0,
                            output: 0.0,
                            cache_read: 0.0,
                            cache_write: 0.0,
                            total: 0.0,
                        },
                    },
                    stop_reason: pi_ai_types::stream::StopReason::Stop,
                    error_message: None,
                    timestamp: 124,
                }),
            )))
            .expect("append assistant message");
    }
}

fn session_header(id: &str) -> SessionHeader {
    SessionHeader {
        version: Some(2),
        id: id.into(),
        timestamp: "2026-05-10T00:00:00.000Z".into(),
        cwd: "/tmp/pi-project".into(),
        parent_session: None,
    }
}

fn message_entry(id: &str, parent_id: Option<&str>, message: AiMessage) -> MessageEntry {
    MessageEntry {
        id: id.into(),
        parent_id: parent_id.map(str::to_owned),
        timestamp: "2026-05-10T00:00:01.000Z".into(),
        message,
    }
}
