use std::time::Instant;

use pi_ai_types::{
    content::{AssistantContentPart, ToolResultContentPart, UserContent, UserContentPart},
    message::{AiMessage, AssistantMessage, ToolResultMessage, UserMessage},
    stream::StopReason,
    tool::ToolCall,
    usage::{Usage, UsageCost},
};
use pi_app_core::{CompactionSettings, prepare_compaction};
use pi_session::{
    CompactionEntry, MessageEntry, ModelChangeEntry, SessionEntry, SessionHeader, SessionStore,
};
use serde_json::{Map, Value, json};

#[test]
fn prepare_compaction_without_previous_compaction_summarizes_older_turns() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("no-previous-compaction.jsonl");
    let mut store = SessionStore::create(&path, session_header("no-previous-compaction")).unwrap();
    store
        .append(SessionEntry::Message(message_entry(
            "u1",
            None,
            user_message("turn one request with context"),
        )))
        .unwrap();
    store
        .append(SessionEntry::Message(message_entry(
            "a1",
            Some("u1"),
            assistant_text_message("turn one reply"),
        )))
        .unwrap();
    store
        .append(SessionEntry::Message(message_entry(
            "u2",
            Some("a1"),
            user_message("keep this request"),
        )))
        .unwrap();
    store
        .append(SessionEntry::Message(message_entry(
            "a2",
            Some("u2"),
            assistant_text_message("keep"),
        )))
        .unwrap();

    let preparation = prepare_compaction(
        &store.active_branch_entries().unwrap(),
        CompactionSettings {
            enabled: true,
            reserve_tokens: 1024,
            keep_recent_tokens: 5,
        },
    )
    .unwrap()
    .expect("compaction should be prepared");

    assert_eq!(preparation.first_kept_entry_id, "u2");
    assert_eq!(
        preparation.settings,
        CompactionSettings {
            enabled: true,
            reserve_tokens: 1024,
            keep_recent_tokens: 5,
        }
    );
    assert_eq!(preparation.previous_summary, None);
    assert!(!preparation.is_split_turn);
    assert_eq!(
        message_texts(&preparation.messages_to_summarize),
        vec!["turn one request with context", "turn one reply"]
    );
    assert!(preparation.turn_prefix_messages.is_empty());
    assert!(preparation.tokens_before > 0);
}

#[test]
#[allow(clippy::too_many_lines)]
fn prepare_compaction_with_previous_compaction_updates_summary_window() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("previous-compaction-update.jsonl");
    let mut store =
        SessionStore::create(&path, session_header("previous-compaction-update")).unwrap();
    store
        .append(SessionEntry::Message(message_entry(
            "u1",
            None,
            user_message("already summarized request"),
        )))
        .unwrap();
    store
        .append(SessionEntry::Message(message_entry(
            "a1",
            Some("u1"),
            assistant_text_message("already summarized reply"),
        )))
        .unwrap();
    store
        .append(SessionEntry::Message(message_entry(
            "u2",
            Some("a1"),
            user_message("previously kept request"),
        )))
        .unwrap();
    store
        .append(SessionEntry::Message(message_entry(
            "a2",
            Some("u2"),
            assistant_text_message("previously kept reply"),
        )))
        .unwrap();
    store
        .append_compaction(CompactionEntry {
            id: "c1".into(),
            parent_id: Some("a2".into()),
            timestamp: "2026-05-12T00:00:05.000Z".into(),
            summary: "Earlier summary".into(),
            first_kept_entry_id: "u2".into(),
            tokens_before: 77,
            details: Some(json!({
                "readFiles": ["README.md"],
                "modifiedFiles": ["src/lib.rs"],
            })),
            from_hook: None,
        })
        .unwrap();
    store
        .append(SessionEntry::Message(message_entry(
            "u3",
            Some("c1"),
            user_message("new request after compaction"),
        )))
        .unwrap();
    store
        .append(SessionEntry::Message(message_entry(
            "a3",
            Some("u3"),
            assistant_text_message("new reply after compaction"),
        )))
        .unwrap();
    store
        .append(SessionEntry::Message(message_entry(
            "u4",
            Some("a3"),
            user_message("keep newest request"),
        )))
        .unwrap();
    store
        .append(SessionEntry::Message(message_entry(
            "a4",
            Some("u4"),
            assistant_text_message("keep"),
        )))
        .unwrap();

    let preparation = prepare_compaction(
        &store.active_branch_entries().unwrap(),
        CompactionSettings {
            enabled: true,
            reserve_tokens: 1024,
            keep_recent_tokens: 6,
        },
    )
    .unwrap()
    .expect("compaction should be prepared");

    assert_eq!(
        preparation.previous_summary.as_deref(),
        Some("Earlier summary")
    );
    assert_eq!(preparation.first_kept_entry_id, "u4");
    assert_eq!(
        message_texts(&preparation.messages_to_summarize),
        vec![
            "previously kept request",
            "previously kept reply",
            "new request after compaction",
            "new reply after compaction",
        ]
    );
    assert_eq!(preparation.file_ops.read_files, vec!["README.md"]);
    assert_eq!(preparation.file_ops.modified_files, vec!["src/lib.rs"]);
}

#[test]
fn prepare_compaction_detects_split_turn_and_collects_turn_prefix_file_ops() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("split-turn.jsonl");
    let mut store = SessionStore::create(&path, session_header("split-turn")).unwrap();
    store
        .append(SessionEntry::Message(message_entry(
            "u1",
            None,
            user_message("older request"),
        )))
        .unwrap();
    store
        .append(SessionEntry::Message(message_entry(
            "a1",
            Some("u1"),
            assistant_text_message("older reply"),
        )))
        .unwrap();
    store
        .append(SessionEntry::Message(message_entry(
            "u2",
            Some("a1"),
            user_message("current request with file work"),
        )))
        .unwrap();
    store
        .append(SessionEntry::Message(message_entry(
            "a2",
            Some("u2"),
            assistant_tool_call_message("read-call", "read", "src/main.rs"),
        )))
        .unwrap();
    store
        .append(SessionEntry::Message(message_entry(
            "t1",
            Some("a2"),
            tool_result_message("read-call", "read", "fn main() {}\n"),
        )))
        .unwrap();
    store
        .append(SessionEntry::Message(message_entry(
            "a3",
            Some("t1"),
            assistant_text_message("recent"),
        )))
        .unwrap();

    let preparation = prepare_compaction(
        &store.active_branch_entries().unwrap(),
        CompactionSettings {
            enabled: true,
            reserve_tokens: 1024,
            keep_recent_tokens: 3,
        },
    )
    .unwrap()
    .expect("compaction should be prepared");

    assert!(preparation.is_split_turn);
    assert_eq!(preparation.first_kept_entry_id, "a3");
    assert_eq!(
        message_texts(&preparation.messages_to_summarize),
        vec!["older request", "older reply"]
    );
    assert!(preparation.messages_to_summarize.iter().any(
        |message| matches!(message, AiMessage::User(user) if user_text(user) == "older request")
    ));
    assert_eq!(
        message_kinds(&preparation.turn_prefix_messages),
        vec!["user", "assistant", "toolResult"]
    );
    assert_eq!(preparation.file_ops.read_files, vec!["src/main.rs"]);
    assert!(preparation.file_ops.modified_files.is_empty());
}

#[test]
fn prepare_compaction_keeps_turn_boundary_when_metadata_precedes_kept_turn() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("metadata-before-turn.jsonl");
    let mut store = SessionStore::create(&path, session_header("metadata-before-turn")).unwrap();
    store
        .append(SessionEntry::Message(message_entry(
            "u1",
            None,
            user_message("older request"),
        )))
        .unwrap();
    store
        .append(SessionEntry::Message(message_entry(
            "a1",
            Some("u1"),
            assistant_text_message("older reply"),
        )))
        .unwrap();
    store
        .append(SessionEntry::ModelChange(ModelChangeEntry {
            id: "m1".into(),
            parent_id: Some("a1".into()),
            timestamp: "2026-05-12T00:00:02.500Z".into(),
            provider: "fake".into(),
            model_id: "fake-model-2".into(),
        }))
        .unwrap();
    store
        .append(SessionEntry::Message(message_entry(
            "u2",
            Some("m1"),
            user_message("kept request"),
        )))
        .unwrap();
    store
        .append(SessionEntry::Message(message_entry(
            "a2",
            Some("u2"),
            assistant_text_message("kept reply"),
        )))
        .unwrap();

    let preparation = prepare_compaction(
        &store.active_branch_entries().unwrap(),
        CompactionSettings {
            enabled: true,
            reserve_tokens: 1024,
            keep_recent_tokens: 4,
        },
    )
    .unwrap()
    .expect("compaction should be prepared");

    assert!(!preparation.is_split_turn);
    assert_eq!(preparation.first_kept_entry_id, "m1");
    assert_eq!(
        message_texts(&preparation.messages_to_summarize),
        vec!["older request", "older reply"]
    );
    assert!(preparation.turn_prefix_messages.is_empty());
}

#[test]
fn prepare_compaction_returns_none_when_leaf_is_compaction() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("leaf-is-compaction.jsonl");
    let mut store = SessionStore::create(&path, session_header("leaf-is-compaction")).unwrap();
    store
        .append(SessionEntry::Message(message_entry(
            "u1",
            None,
            user_message("request"),
        )))
        .unwrap();
    store
        .append_compaction(CompactionEntry {
            id: "c1".into(),
            parent_id: Some("u1".into()),
            timestamp: "2026-05-12T00:00:02.000Z".into(),
            summary: "summary".into(),
            first_kept_entry_id: "u1".into(),
            tokens_before: 10,
            details: None,
            from_hook: None,
        })
        .unwrap();

    let preparation = prepare_compaction(
        &store.active_branch_entries().unwrap(),
        CompactionSettings::default(),
    )
    .unwrap();

    assert!(preparation.is_none());
}

#[test]
fn prepare_compaction_returns_none_when_branch_already_fits_budget() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("already-fits-budget.jsonl");
    let mut store = SessionStore::create(&path, session_header("already-fits-budget")).unwrap();
    store
        .append(SessionEntry::Message(message_entry(
            "u1",
            None,
            user_message("short request"),
        )))
        .unwrap();
    store
        .append(SessionEntry::Message(message_entry(
            "a1",
            Some("u1"),
            assistant_text_message("short reply"),
        )))
        .unwrap();

    let preparation = prepare_compaction(
        &store.active_branch_entries().unwrap(),
        CompactionSettings {
            enabled: true,
            reserve_tokens: 1024,
            keep_recent_tokens: 100,
        },
    )
    .unwrap();

    assert!(preparation.is_none());
}

#[test]
fn prepare_compaction_returns_none_when_disabled() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("disabled.jsonl");
    let mut store = SessionStore::create(&path, session_header("disabled")).unwrap();
    store
        .append(SessionEntry::Message(message_entry(
            "u1",
            None,
            user_message("request"),
        )))
        .unwrap();
    store
        .append(SessionEntry::Message(message_entry(
            "a1",
            Some("u1"),
            assistant_text_message("reply"),
        )))
        .unwrap();

    let preparation = prepare_compaction(
        &store.active_branch_entries().unwrap(),
        CompactionSettings {
            enabled: false,
            reserve_tokens: 1024,
            keep_recent_tokens: 1,
        },
    )
    .unwrap();

    assert!(preparation.is_none());
}

#[test]
fn large_branch_preparation_stays_deterministic() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("large-branch-deterministic.jsonl");
    let mut store =
        SessionStore::create(&path, session_header("large-branch-deterministic")).unwrap();
    let mut parent_id: Option<String> = None;

    for index in 0..40 {
        let user_id = format!("u{index}");
        let assistant_id = format!("a{index}");
        let user_parent = parent_id.clone();
        store
            .append(SessionEntry::Message(message_entry(
                &user_id,
                user_parent.as_deref(),
                user_message(&format!("request {index} {}", "x".repeat(20))),
            )))
            .unwrap();
        store
            .append(SessionEntry::Message(message_entry(
                &assistant_id,
                Some(&user_id),
                if index % 5 == 0 {
                    assistant_tool_call_message(
                        &format!("call-{index}"),
                        "edit",
                        &format!("src/file-{index}.rs"),
                    )
                } else {
                    assistant_text_message(&format!("reply {index} {}", "y".repeat(12)))
                },
            )))
            .unwrap();
        parent_id = Some(assistant_id);
    }

    let branch_entries = store.active_branch_entries().unwrap();
    let settings = CompactionSettings {
        enabled: true,
        reserve_tokens: 4096,
        keep_recent_tokens: 80,
    };

    let first = prepare_compaction(&branch_entries, settings.clone())
        .unwrap()
        .expect("first preparation");
    let second = prepare_compaction(&branch_entries, settings)
        .unwrap()
        .expect("second preparation");

    assert_eq!(first, second);
}

#[test]
#[ignore = "performance smoke; run explicitly with --ignored --nocapture"]
fn large_branch_compaction_preparation_under_budget() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("large-branch-prep-perf.jsonl");
    let mut store = SessionStore::create(&path, session_header("large-branch-prep-perf")).unwrap();
    let mut parent_id: Option<String> = None;

    for index in 0..5_000 {
        let user_id = format!("u{index}");
        let assistant_id = format!("a{index}");
        let user_parent = parent_id.clone();
        store
            .append(SessionEntry::Message(message_entry(
                &user_id,
                user_parent.as_deref(),
                user_message(&format!("request {index} {}", "x".repeat(20))),
            )))
            .unwrap();
        store
            .append(SessionEntry::Message(message_entry(
                &assistant_id,
                Some(&user_id),
                assistant_text_message(&format!("reply {index} {}", "y".repeat(20))),
            )))
            .unwrap();
        parent_id = Some(assistant_id);
    }

    let branch_entries = store.active_branch_entries().unwrap();
    assert_eq!(branch_entries.len(), 10_000);

    let started = Instant::now();
    let preparation = prepare_compaction(
        &branch_entries,
        CompactionSettings {
            enabled: true,
            reserve_tokens: 4096,
            keep_recent_tokens: 2_000,
        },
    )
    .unwrap()
    .expect("large branch should prepare compaction");
    let elapsed = started.elapsed();

    println!(
        "compaction_prepare entries=10000 elapsed_ms={} first_kept={}",
        elapsed.as_millis(),
        preparation.first_kept_entry_id
    );
    assert!(
        elapsed.as_millis() < 1_000,
        "preparing compaction for 10000 entries took {elapsed:?}"
    );
}

fn session_header(id: &str) -> SessionHeader {
    SessionHeader {
        version: Some(3),
        id: id.into(),
        timestamp: "2026-05-12T00:00:00.000Z".into(),
        cwd: "/tmp/pi-app-core".into(),
        parent_session: None,
    }
}

fn message_entry(id: &str, parent_id: Option<&str>, message: AiMessage) -> MessageEntry {
    MessageEntry {
        id: id.into(),
        parent_id: parent_id.map(str::to_owned),
        timestamp: "2026-05-12T00:00:01.000Z".into(),
        message,
    }
}

fn user_message(text: &str) -> AiMessage {
    AiMessage::User(UserMessage {
        content: UserContent::Parts(vec![UserContentPart::Text {
            text: text.into(),
            text_signature: None,
        }]),
        timestamp: 1,
    })
}

fn assistant_text_message(text: &str) -> AiMessage {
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
        usage: usage(),
        stop_reason: StopReason::Stop,
        error_message: None,
        timestamp: 2,
    })
}

fn assistant_tool_call_message(call_id: &str, name: &str, path: &str) -> AiMessage {
    let mut arguments = Map::new();
    arguments.insert("path".into(), Value::String(path.into()));

    AiMessage::Assistant(AssistantMessage {
        content: vec![AssistantContentPart::ToolCall(ToolCall {
            id: call_id.into(),
            name: name.into(),
            arguments,
            thought_signature: None,
        })],
        api: "fake".into(),
        provider: "fake".into(),
        model: "fake-model".into(),
        response_model: None,
        response_id: None,
        diagnostics: Vec::new(),
        usage: usage(),
        stop_reason: StopReason::ToolUse,
        error_message: None,
        timestamp: 3,
    })
}

fn tool_result_message(call_id: &str, tool_name: &str, text: &str) -> AiMessage {
    AiMessage::ToolResult(ToolResultMessage {
        tool_call_id: call_id.into(),
        tool_name: tool_name.into(),
        content: vec![ToolResultContentPart::Text {
            text: text.into(),
            text_signature: None,
        }],
        details: None,
        is_error: false,
        timestamp: 4,
    })
}

fn usage() -> Usage {
    Usage {
        input: 1,
        output: 1,
        cache_read: 0,
        cache_write: 0,
        total_tokens: 2,
        cost: UsageCost {
            input: 0.0,
            output: 0.0,
            cache_read: 0.0,
            cache_write: 0.0,
            total: 0.0,
        },
    }
}

fn message_texts(messages: &[AiMessage]) -> Vec<&str> {
    messages
        .iter()
        .filter_map(|message| match message {
            AiMessage::User(user) => Some(user_text(user)),
            AiMessage::Assistant(assistant) => {
                assistant.content.iter().find_map(|part| match part {
                    AssistantContentPart::Text { text, .. } => Some(text.as_str()),
                    AssistantContentPart::Thinking { .. } | AssistantContentPart::ToolCall(_) => {
                        None
                    }
                })
            }
            AiMessage::ToolResult(tool_result) => {
                tool_result.content.iter().find_map(|part| match part {
                    ToolResultContentPart::Text { text, .. } => Some(text.as_str()),
                    ToolResultContentPart::Image { .. } => None,
                })
            }
        })
        .collect()
}

fn message_kinds(messages: &[AiMessage]) -> Vec<&'static str> {
    messages
        .iter()
        .map(|message| match message {
            AiMessage::User(_) => "user",
            AiMessage::Assistant(_) => "assistant",
            AiMessage::ToolResult(_) => "toolResult",
        })
        .collect()
}

fn user_text(user: &UserMessage) -> &str {
    match &user.content {
        UserContent::Text(text) => text.as_str(),
        UserContent::Parts(parts) => parts
            .iter()
            .find_map(|part| match part {
                UserContentPart::Text { text, .. } => Some(text.as_str()),
                UserContentPart::Image { .. } => None,
            })
            .unwrap(),
    }
}
