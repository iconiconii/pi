use std::{
    fs::{self, File, FileTimes},
    time::{Duration, SystemTime},
};

use pi_ai_types::message::AiMessage;
use pi_ai_types::{
    content::{AssistantContentPart, UserContent, UserContentPart},
    message::{AssistantMessage, UserMessage},
    stream::StopReason,
    usage::{Usage, UsageCost},
};
use pi_session::{MessageEntry, SessionEntry, SessionHeader, SessionStore};
use pi_session::{ModelChangeEntry, SessionError, SessionInfoEntry};
use pi_session::{list_sessions, resolve_session};

#[test]
fn path_returns_backing_path() {
    let temp_dir = tempfile::tempdir().expect("create temp dir");
    let path = temp_dir.path().join("session.jsonl");

    let store =
        SessionStore::create(&path, session_header("session-path")).expect("create session store");

    assert_eq!(store.path(), path.as_path());
}

#[test]
fn list_sessions_sorts_by_modified_time_descending() {
    let temp_dir = tempfile::tempdir().expect("create temp dir");
    let older = temp_dir.path().join("older.jsonl");
    let newer = temp_dir.path().join("newer.jsonl");
    SessionStore::create(&older, session_header("older-session")).expect("create older");
    SessionStore::create(&newer, session_header("newer-session")).expect("create newer");
    set_modified(&older, SystemTime::UNIX_EPOCH + Duration::from_secs(10));
    set_modified(&newer, SystemTime::UNIX_EPOCH + Duration::from_secs(20));

    let sessions = list_sessions(temp_dir.path()).expect("list sessions");

    assert_eq!(sessions.len(), 2);
    assert_eq!(sessions[0].id, "newer-session");
    assert_eq!(sessions[1].id, "older-session");
    assert_eq!(sessions[0].path, newer);
}

#[test]
fn resolve_session_accepts_absolute_path() {
    let temp_dir = tempfile::tempdir().expect("create temp dir");
    let path = temp_dir.path().join("explicit.jsonl");
    SessionStore::create(&path, session_header("explicit-session")).expect("create session");

    let resolved = resolve_session(temp_dir.path(), path.to_str().unwrap()).expect("resolve path");

    assert_eq!(resolved, path);
}

#[test]
fn resolve_session_accepts_exact_id() {
    let temp_dir = tempfile::tempdir().expect("create temp dir");
    let path = temp_dir.path().join("session-file.jsonl");
    SessionStore::create(&path, session_header("exact-session")).expect("create session");

    let resolved = resolve_session(temp_dir.path(), "exact-session").expect("resolve id");

    assert_eq!(resolved, path);
}

#[test]
fn resolve_session_accepts_unambiguous_partial_id() {
    let temp_dir = tempfile::tempdir().expect("create temp dir");
    let path = temp_dir.path().join("first.jsonl");
    SessionStore::create(&path, session_header("abcdef-session")).expect("create first");
    SessionStore::create(
        temp_dir.path().join("second.jsonl"),
        session_header("123456-session"),
    )
    .expect("create second");

    let resolved = resolve_session(temp_dir.path(), "abcdef").expect("resolve partial");

    assert_eq!(resolved, path);
}

#[test]
fn resolve_session_rejects_ambiguous_partial_id() {
    let temp_dir = tempfile::tempdir().expect("create temp dir");
    SessionStore::create(
        temp_dir.path().join("first.jsonl"),
        session_header("abcdef-one"),
    )
    .expect("create first");
    SessionStore::create(
        temp_dir.path().join("second.jsonl"),
        session_header("abcdef-two"),
    )
    .expect("create second");

    let error =
        resolve_session(temp_dir.path(), "abcdef").expect_err("partial should be ambiguous");

    assert!(matches!(
        error,
        SessionError::AmbiguousSessionSelector { selector } if selector == "abcdef"
    ));
}

#[test]
fn appends_and_loads_jsonl_entries() {
    let temp_dir = tempfile::tempdir().expect("create temp dir");
    let path = temp_dir.path().join("session.jsonl");
    let header = session_header("session-temp");

    let mut store = SessionStore::create(&path, header.clone()).expect("create session store");
    store
        .append(SessionEntry::Message(message_entry(
            "entry-1",
            None,
            AiMessage::User(UserMessage {
                content: UserContent::Parts(vec![UserContentPart::Text {
                    text: "hello".into(),
                    text_signature: None,
                }]),
                timestamp: 123,
            }),
        )))
        .expect("append message entry");

    let reopened = SessionStore::open(&path).expect("open session store");

    assert_eq!(reopened.header(), &header);
    assert_eq!(reopened.entries().len(), 2);
    assert_eq!(
        reopened
            .active_messages()
            .expect("load active messages")
            .len(),
        1
    );
}

#[test]
fn parses_representative_ts_session_fixture() {
    let path = "tests/fixtures/basic-ts-session.jsonl";

    let store = SessionStore::open(path).expect("open fixture");

    assert_eq!(store.header().id, "session-1");
    assert_eq!(
        store.active_messages().expect("load active messages").len(),
        2
    );
}

#[test]
fn last_entry_id_returns_latest_non_header_branch_entry_id() {
    let temp_dir = tempfile::tempdir().expect("create temp dir");
    let path = temp_dir.path().join("last-entry.jsonl");
    let mut store =
        SessionStore::create(&path, session_header("session-last-entry")).expect("create");

    assert_eq!(store.last_entry_id(), None);

    store
        .append(SessionEntry::Message(message_entry(
            "root",
            None,
            user_message("root"),
        )))
        .expect("append root");
    store
        .append(SessionEntry::SessionInfo(SessionInfoEntry {
            id: "session-info".into(),
            parent_id: Some("root".into()),
            timestamp: "2026-05-10T00:00:02.000Z".into(),
            name: Some("Named session".into()),
        }))
        .expect("append session info");

    assert_eq!(store.last_entry_id(), Some("session-info"));
}

#[test]
fn active_messages_follow_leaf_branch_only() {
    let temp_dir = tempfile::tempdir().expect("create temp dir");
    let path = temp_dir.path().join("session.jsonl");
    let header = session_header("session-branches");
    let mut store = SessionStore::create(&path, header).expect("create session store");

    store
        .append(SessionEntry::Message(message_entry(
            "root",
            None,
            user_message("root"),
        )))
        .expect("append root");
    store
        .append(SessionEntry::Message(message_entry(
            "side-branch",
            Some("root"),
            user_message("side"),
        )))
        .expect("append side branch");
    store
        .append(SessionEntry::Message(message_entry(
            "active-leaf",
            Some("root"),
            assistant_message("active"),
        )))
        .expect("append active leaf");

    let active_messages = store.active_messages().expect("load active messages");

    assert_eq!(active_messages.len(), 2);
    assert_eq!(active_messages[0], user_message("root"));
    assert_eq!(active_messages[1], assistant_message("active"));
}

#[test]
fn fork_to_copies_active_branch_and_sets_parent_session() {
    let temp_dir = tempfile::tempdir().expect("create temp dir");
    let source_path = temp_dir.path().join("source.jsonl");
    let fork_path = temp_dir.path().join("fork.jsonl");
    let mut source =
        SessionStore::create(&source_path, session_header("session-source")).expect("create");

    source
        .append(SessionEntry::Message(message_entry(
            "root",
            None,
            user_message("root"),
        )))
        .expect("append root");
    source
        .append(SessionEntry::Message(message_entry(
            "side-branch",
            Some("root"),
            user_message("side"),
        )))
        .expect("append side branch");
    source
        .append(SessionEntry::Message(message_entry(
            "active-leaf",
            Some("root"),
            assistant_message("active"),
        )))
        .expect("append active leaf");

    let fork_header = SessionHeader {
        parent_session: Some(source_path.to_string_lossy().into_owned()),
        ..session_header("session-fork")
    };
    let fork = source
        .fork_to(&fork_path, fork_header.clone())
        .expect("fork session");
    let reopened = SessionStore::open(&fork_path).expect("open forked session");

    assert_eq!(fork.path(), fork_path.as_path());
    assert_eq!(reopened.header(), &fork_header);
    assert_eq!(
        reopened.entries(),
        &[
            SessionEntry::Session(fork_header),
            SessionEntry::Message(message_entry("root", None, user_message("root"))),
            SessionEntry::Message(message_entry(
                "active-leaf",
                Some("root"),
                assistant_message("active"),
            )),
        ]
    );
}

#[test]
fn fork_to_errors_without_overwriting_existing_target() {
    let temp_dir = tempfile::tempdir().expect("create temp dir");
    let source_path = temp_dir.path().join("source.jsonl");
    let mut source =
        SessionStore::create(&source_path, session_header("session-source")).expect("create");
    source
        .append(SessionEntry::Message(message_entry(
            "root",
            None,
            user_message("root"),
        )))
        .expect("append root");
    let before = fs::read_to_string(&source_path).expect("read source before fork");

    let error = source
        .fork_to(&source_path, session_header("session-fork"))
        .expect_err("fork to source path should fail");
    let after = fs::read_to_string(&source_path).expect("read source after fork");

    assert!(matches!(error, SessionError::Io(_)));
    assert_eq!(after, before);
}

#[test]
fn open_errors_on_missing_header() {
    let temp_dir = tempfile::tempdir().expect("create temp dir");
    let path = temp_dir.path().join("empty.jsonl");
    fs::write(&path, "").expect("write empty session");

    let error = SessionStore::open(&path).expect_err("missing header should fail");

    assert!(matches!(error, SessionError::MissingHeader));
}

#[test]
fn open_errors_on_invalid_first_entry() {
    let temp_dir = tempfile::tempdir().expect("create temp dir");
    let path = temp_dir.path().join("invalid-first.jsonl");
    fs::write(
        &path,
        serde_json::to_string(&SessionEntry::Message(message_entry(
            "entry-1",
            None,
            user_message("hello"),
        )))
        .expect("serialize entry"),
    )
    .expect("write invalid session");

    let error = SessionStore::open(&path).expect_err("invalid first entry should fail");

    assert!(matches!(error, SessionError::InvalidFirstEntry));
}

#[test]
fn open_errors_on_malformed_json_line() {
    let temp_dir = tempfile::tempdir().expect("create temp dir");
    let path = temp_dir.path().join("malformed.jsonl");
    let header = serde_json::to_string(&SessionEntry::Session(session_header("session-bad-json")))
        .expect("serialize header");
    fs::write(&path, format!("{header}\n{{not json}}\n")).expect("write malformed session");

    let error = SessionStore::open(&path).expect_err("malformed line should fail");

    assert!(matches!(error, SessionError::Json { line: 2, .. }));
}

#[test]
fn active_messages_errors_on_missing_parent_in_active_leaf_chain() {
    let temp_dir = tempfile::tempdir().expect("create temp dir");
    let path = temp_dir.path().join("missing-parent.jsonl");
    let mut store =
        SessionStore::create(&path, session_header("session-missing-parent")).expect("create");
    store
        .append(SessionEntry::Message(message_entry(
            "active-leaf",
            Some("missing-parent"),
            user_message("leaf"),
        )))
        .expect("append active leaf");

    let error = store
        .active_messages()
        .expect_err("missing parent should fail");

    assert!(matches!(
        error,
        SessionError::MissingParent {
            id,
            parent_id
        } if id == "active-leaf" && parent_id == "missing-parent"
    ));
}

#[test]
fn active_messages_errors_on_cycle_in_active_leaf_chain() {
    let temp_dir = tempfile::tempdir().expect("create temp dir");
    let path = temp_dir.path().join("cycle.jsonl");
    let mut store = SessionStore::create(&path, session_header("session-cycle")).expect("create");
    store
        .append(SessionEntry::Message(message_entry(
            "entry-a",
            Some("entry-b"),
            user_message("a"),
        )))
        .expect("append a");
    store
        .append(SessionEntry::Message(message_entry(
            "entry-b",
            Some("entry-a"),
            assistant_message("b"),
        )))
        .expect("append b");

    let error = store.active_messages().expect_err("cycle should fail");

    assert!(matches!(error, SessionError::BranchCycle { id } if id == "entry-b"));
}

#[test]
fn active_messages_errors_on_duplicate_entry_ids() {
    let temp_dir = tempfile::tempdir().expect("create temp dir");
    let path = temp_dir.path().join("duplicate.jsonl");
    let mut store =
        SessionStore::create(&path, session_header("session-duplicate")).expect("create");
    store
        .append(SessionEntry::Message(message_entry(
            "duplicate",
            None,
            user_message("first"),
        )))
        .expect("append first");
    store
        .append(SessionEntry::Message(message_entry(
            "duplicate",
            None,
            user_message("second"),
        )))
        .expect("append duplicate");

    let error = store
        .active_messages()
        .expect_err("duplicate ids should fail");

    assert!(matches!(error, SessionError::DuplicateEntryId { id } if id == "duplicate"));
}

#[test]
fn active_messages_uses_latest_metadata_leaf() {
    let temp_dir = tempfile::tempdir().expect("create temp dir");
    let path = temp_dir.path().join("metadata-leaf.jsonl");
    let mut store =
        SessionStore::create(&path, session_header("session-metadata-leaf")).expect("create");
    store
        .append(SessionEntry::Message(message_entry(
            "root",
            None,
            user_message("root"),
        )))
        .expect("append root");
    store
        .append(SessionEntry::ModelChange(ModelChangeEntry {
            id: "model-change".into(),
            parent_id: Some("root".into()),
            timestamp: "2026-05-10T00:00:02.000Z".into(),
            provider: "fake".into(),
            model_id: "fake-model-2".into(),
        }))
        .expect("append metadata leaf");

    let active_messages = store.active_messages().expect("load active messages");

    assert_eq!(active_messages, vec![user_message("root")]);
}

#[test]
fn active_messages_uses_session_info_as_latest_leaf() {
    let temp_dir = tempfile::tempdir().expect("create temp dir");
    let path = temp_dir.path().join("session-info-leaf.jsonl");
    let mut store =
        SessionStore::create(&path, session_header("session-info-leaf")).expect("create");
    store
        .append(SessionEntry::Message(message_entry(
            "root",
            None,
            user_message("root"),
        )))
        .expect("append root");
    store
        .append(SessionEntry::SessionInfo(SessionInfoEntry {
            id: "session-info".into(),
            parent_id: Some("root".into()),
            timestamp: "2026-05-10T00:00:02.000Z".into(),
            name: Some("Named session".into()),
        }))
        .expect("append session info leaf");

    let active_messages = store.active_messages().expect("load active messages");

    assert_eq!(active_messages, vec![user_message("root")]);
}

#[test]
fn append_errors_when_backing_file_is_missing() {
    let temp_dir = tempfile::tempdir().expect("create temp dir");
    let path = temp_dir.path().join("deleted.jsonl");
    let mut store = SessionStore::create(&path, session_header("session-deleted")).expect("create");
    fs::remove_file(&path).expect("remove backing file");

    let error = store
        .append(SessionEntry::Message(message_entry(
            "entry-1",
            None,
            user_message("hello"),
        )))
        .expect_err("append should fail after backing file is deleted");

    assert!(matches!(error, SessionError::Io(_)));
}

#[test]
fn malformed_json_is_reported_as_parse_error_not_serialize_error() {
    let temp_dir = tempfile::tempdir().expect("create temp dir");
    let path = temp_dir.path().join("parse-not-serialize.jsonl");
    fs::write(&path, "{\"type\":\"session\"}\n").expect("write invalid header json");

    let error = SessionStore::open(&path).expect_err("invalid json should fail");

    assert!(matches!(error, SessionError::Json { .. }));
    assert!(!matches!(error, SessionError::Serialize { .. }));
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

fn set_modified(path: &std::path::Path, modified: SystemTime) {
    let file = File::options()
        .write(true)
        .open(path)
        .expect("open session for timestamp update");
    file.set_times(FileTimes::new().set_modified(modified))
        .expect("set modified time");
}

fn message_entry(id: &str, parent_id: Option<&str>, message: AiMessage) -> MessageEntry {
    MessageEntry {
        id: id.into(),
        parent_id: parent_id.map(str::to_owned),
        timestamp: "2026-05-10T00:00:01.000Z".into(),
        message,
    }
}

fn user_message(text: &str) -> AiMessage {
    AiMessage::User(UserMessage {
        content: UserContent::Parts(vec![UserContentPart::Text {
            text: text.into(),
            text_signature: None,
        }]),
        timestamp: 123,
    })
}

fn assistant_message(text: &str) -> AiMessage {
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
        usage: Usage {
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
        },
        stop_reason: StopReason::Stop,
        error_message: None,
        timestamp: 124,
    })
}
