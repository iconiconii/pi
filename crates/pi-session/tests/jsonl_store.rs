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
use pi_session::{
    BranchSummaryEntry, CompactionEntry, CustomMessageEntry, LabelEntry, MessageEntry,
    ModelChangeEntry, SessionEntry, SessionError, SessionHeader, SessionInfoEntry, SessionStore,
    SessionTreeEntryType,
};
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
fn opens_typescript_tree_compaction_fixture() {
    let store = SessionStore::open("tests/fixtures/tree-compaction-ts-session.jsonl")
        .expect("open fixture");

    assert_eq!(store.header().id, "session-tree-compaction");
    assert_eq!(store.entries().len(), 10);
    assert_eq!(store.last_entry_id(), Some("x1"));
}

#[test]
fn tree_includes_labels_and_active_path() {
    let store = SessionStore::open("tests/fixtures/tree-compaction-ts-session.jsonl")
        .expect("open fixture");

    let tree = store.session_tree().expect("build session tree");

    assert_eq!(tree.active_leaf_id.as_deref(), Some("x1"));
    assert_eq!(tree.roots, vec!["u1"]);

    let nodes = tree
        .nodes
        .iter()
        .map(|node| (node.entry_id.as_str(), node))
        .collect::<std::collections::HashMap<_, _>>();

    let root = nodes.get("u1").expect("root node");
    assert_eq!(root.parent_id, None);
    assert_eq!(root.children, vec!["a1", "bs1"]);
    assert_eq!(root.entry_type, SessionTreeEntryType::Message);
    assert_eq!(root.label.as_deref(), Some("root request"));
    assert_eq!(
        root.label_timestamp.as_deref(),
        Some("2026-05-12T00:00:03.000Z")
    );
    assert!(root.on_active_path);
    assert_eq!(root.timestamp, "2026-05-12T00:00:01.000Z");

    let inactive_leaf = nodes.get("a1").expect("inactive leaf");
    assert!(!inactive_leaf.on_active_path);
    assert_eq!(inactive_leaf.entry_type, SessionTreeEntryType::Message);

    let branch_summary = nodes.get("bs1").expect("branch summary");
    assert!(branch_summary.on_active_path);
    assert_eq!(branch_summary.children, vec!["u2"]);
    assert_eq!(
        branch_summary.entry_type,
        SessionTreeEntryType::BranchSummary
    );

    let custom_leaf = nodes.get("x1").expect("custom leaf");
    assert!(custom_leaf.on_active_path);
    assert!(custom_leaf.children.is_empty());
    assert_eq!(custom_leaf.entry_type, SessionTreeEntryType::Custom);
}

#[test]
fn session_tree_errors_on_disconnected_cycle() {
    let temp_dir = tempfile::tempdir().expect("create temp dir");
    let path = temp_dir.path().join("tree-disconnected-cycle.jsonl");
    let mut store =
        SessionStore::create(&path, session_header("session-disconnected-cycle")).expect("create");
    store
        .append(SessionEntry::Message(message_entry(
            "root",
            None,
            user_message("root"),
        )))
        .expect("append root");
    store
        .append(SessionEntry::Message(message_entry(
            "active",
            Some("root"),
            assistant_message("active"),
        )))
        .expect("append active leaf");
    store
        .append(SessionEntry::Message(message_entry(
            "cycle-a",
            Some("cycle-b"),
            user_message("cycle a"),
        )))
        .expect("append cycle a");
    store
        .append(SessionEntry::Message(message_entry(
            "cycle-b",
            Some("cycle-a"),
            assistant_message("cycle b"),
        )))
        .expect("append cycle b");
    store
        .append_session_info_entry(SessionInfoEntry {
            id: "active-info".into(),
            parent_id: Some("active".into()),
            timestamp: "2026-05-12T00:00:05.000Z".into(),
            name: Some("active branch".into()),
        })
        .expect("append active session info");

    let error = store
        .session_tree()
        .expect_err("disconnected cycle should be rejected");

    assert!(
        matches!(error, SessionError::BranchCycle { id } if id == "cycle-a" || id == "cycle-b")
    );
}

#[test]
fn switch_leaf_changes_active_branch_without_rewriting_file() {
    let temp_dir = tempfile::tempdir().expect("create temp dir");
    let path = temp_dir.path().join("tree-switch.jsonl");
    fs::copy("tests/fixtures/tree-compaction-ts-session.jsonl", &path).expect("copy fixture");
    let before = fs::read_to_string(&path).expect("read before switch");

    let mut store = SessionStore::open(&path).expect("open fixture copy");

    assert_eq!(store.leaf_id(), Some("x1"));

    store.switch_leaf("a1").expect("switch to alternate leaf");

    let active_branch = store.active_branch_entries().expect("active branch");
    let after = fs::read_to_string(&path).expect("read after switch");

    assert_eq!(store.leaf_id(), Some("a1"));
    assert_eq!(
        active_branch
            .iter()
            .filter_map(|entry| match entry {
                SessionEntry::Message(entry) => Some(entry.id.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>(),
        vec!["u1", "a1"]
    );
    assert_eq!(after, before);
}

#[test]
fn append_advances_active_cursor_after_switching_to_non_terminal_entry() {
    let temp_dir = tempfile::tempdir().expect("create temp dir");
    let path = temp_dir.path().join("cursor-advance.jsonl");
    let mut store =
        SessionStore::create(&path, session_header("session-cursor-advance")).expect("create");

    store
        .append(SessionEntry::Message(message_entry(
            "root",
            None,
            user_message("root"),
        )))
        .expect("append root");
    store
        .append(SessionEntry::Message(message_entry(
            "left-leaf",
            Some("root"),
            assistant_message("left"),
        )))
        .expect("append left leaf");
    store
        .append(SessionEntry::Message(message_entry(
            "right-leaf",
            Some("root"),
            assistant_message("right"),
        )))
        .expect("append right leaf");

    store.switch_leaf("root").expect("switch to root cursor");
    store
        .append(SessionEntry::Message(message_entry(
            "continued-user",
            Some("root"),
            user_message("continued"),
        )))
        .expect("append continued user");
    store
        .append(SessionEntry::Message(message_entry(
            "continued-assistant",
            Some("continued-user"),
            assistant_message("continued reply"),
        )))
        .expect("append continued assistant");

    let active_messages = store.active_messages().expect("active messages");
    let active_branch = store.active_branch_entries().expect("active branch");
    let tree = store.session_tree().expect("session tree");

    assert_eq!(store.leaf_id(), Some("continued-assistant"));
    assert_eq!(
        active_messages,
        vec![
            user_message("root"),
            user_message("continued"),
            assistant_message("continued reply"),
        ]
    );
    assert_eq!(
        active_branch
            .iter()
            .filter_map(|entry| match entry {
                SessionEntry::Message(entry) => Some(entry.id.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>(),
        vec!["root", "continued-user", "continued-assistant"]
    );
    assert_eq!(tree.active_leaf_id.as_deref(), Some("continued-assistant"));
    assert!(
        tree.nodes
            .iter()
            .find(|node| node.entry_id == "continued-assistant")
            .expect("continued assistant node")
            .on_active_path
    );
}

#[test]
fn tree_compaction_fixture_active_messages_follow_non_message_entries() {
    let store = SessionStore::open("tests/fixtures/tree-compaction-ts-session.jsonl")
        .expect("open fixture");

    let active_messages = store.active_messages().expect("load active messages");

    assert_eq!(
        active_messages,
        vec![
            AiMessage::User(UserMessage {
                content: UserContent::Text(
                    "Compaction summary (tokens before: 1234): Compacted old context".into(),
                ),
                timestamp: 0,
            }),
            AiMessage::User(UserMessage {
                content: UserContent::Text("continue branch".into()),
                timestamp: 1_778_515_205_000,
            }),
            AiMessage::Assistant(AssistantMessage {
                content: vec![AssistantContentPart::Text {
                    text: "branch done".into(),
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
                timestamp: 1_778_515_207_000,
            }),
        ]
    );
}

#[test]
fn active_messages_include_compaction_summary_and_kept_messages() {
    let store = SessionStore::open("tests/fixtures/tree-compaction-ts-session.jsonl")
        .expect("open fixture");

    let messages = store.active_messages().expect("load active messages");

    assert!(messages.iter().any(|message| {
        message_text_content(message).is_some_and(|text| text.contains("Compacted old context"))
    }));
    assert!(messages.iter().any(|message| {
        message_text_content(message).is_some_and(|text| text == "continue branch")
    }));
    assert!(
        !messages
            .iter()
            .any(|message| { message_text_content(message).is_some_and(|text| text == "start") })
    );
}

#[test]
fn branch_summary_contributes_context_message() {
    let temp_dir = tempfile::tempdir().expect("create temp dir");
    let path = temp_dir.path().join("branch-summary-context.jsonl");
    let mut store = SessionStore::create(&path, session_header("session-branch-summary-context"))
        .expect("create");
    store
        .append(SessionEntry::Message(message_entry(
            "root",
            None,
            user_message("root"),
        )))
        .expect("append root");
    store
        .append_branch_summary(BranchSummaryEntry {
            id: "bs1".into(),
            parent_id: Some("root".into()),
            timestamp: "2026-05-12T00:00:02.000Z".into(),
            from_id: "root".into(),
            summary: "Alternative branch context".into(),
            details: None,
            from_hook: None,
        })
        .expect("append branch summary");
    store
        .append(SessionEntry::Message(message_entry(
            "leaf",
            Some("bs1"),
            assistant_message("leaf"),
        )))
        .expect("append leaf");

    let messages = store.active_messages().expect("load active messages");

    assert!(messages.iter().any(|message| {
        message_text_content(message)
            .is_some_and(|text| text.contains("Alternative branch context"))
    }));
}

#[test]
fn supported_custom_message_contributes_context_on_non_compacted_path() {
    let temp_dir = tempfile::tempdir().expect("create temp dir");
    let path = temp_dir.path().join("custom-message-supported.jsonl");
    let mut store = SessionStore::create(&path, session_header("session-custom-message-supported"))
        .expect("create");
    store
        .append(SessionEntry::Message(message_entry(
            "root",
            None,
            user_message("root"),
        )))
        .expect("append root");
    store
        .append(SessionEntry::CustomMessage(CustomMessageEntry {
            id: "cm1".into(),
            parent_id: Some("root".into()),
            timestamp: "2026-05-12T00:00:02.000Z".into(),
            custom_type: "fixture".into(),
            content: serde_json::json!([
                { "type": "text", "text": "custom context line 1" },
                { "type": "text", "text": "custom context line 2" }
            ]),
            details: None,
            display: true,
        }))
        .expect("append custom message");
    store
        .append(SessionEntry::Message(message_entry(
            "leaf",
            Some("cm1"),
            assistant_message("leaf"),
        )))
        .expect("append leaf");

    let messages = store.active_messages().expect("load active messages");

    assert!(messages.iter().any(|message| {
        message_text_content(message)
            .is_some_and(|text| text == "custom context line 1\ncustom context line 2")
    }));
}

#[test]
fn supported_custom_message_before_compaction_boundary_is_excluded() {
    let temp_dir = tempfile::tempdir().expect("create temp dir");
    let path = temp_dir
        .path()
        .join("custom-message-compaction-window.jsonl");
    let mut store = SessionStore::create(
        &path,
        session_header("session-custom-message-compaction-window"),
    )
    .expect("create");
    store
        .append(SessionEntry::Message(message_entry(
            "root",
            None,
            user_message("root"),
        )))
        .expect("append root");
    store
        .append(SessionEntry::CustomMessage(CustomMessageEntry {
            id: "cm1".into(),
            parent_id: Some("root".into()),
            timestamp: "2026-05-12T00:00:02.000Z".into(),
            custom_type: "fixture".into(),
            content: serde_json::json!("custom before boundary"),
            details: None,
            display: true,
        }))
        .expect("append custom message");
    store
        .append(SessionEntry::Message(message_entry(
            "kept",
            Some("cm1"),
            user_message("kept"),
        )))
        .expect("append kept");
    store
        .append_compaction(CompactionEntry {
            id: "c1".into(),
            parent_id: Some("kept".into()),
            timestamp: "2026-05-12T00:00:03.000Z".into(),
            summary: "summary".into(),
            first_kept_entry_id: "kept".into(),
            tokens_before: 42,
            details: None,
            from_hook: None,
        })
        .expect("append compaction");
    store
        .append(SessionEntry::Message(message_entry(
            "leaf",
            Some("c1"),
            assistant_message("leaf"),
        )))
        .expect("append leaf");

    let messages = store.active_messages().expect("load active messages");

    assert!(!messages.iter().any(|message| {
        message_text_content(message).is_some_and(|text| text == "custom before boundary")
    }));
    assert!(
        messages
            .iter()
            .any(|message| { message_text_content(message).is_some_and(|text| text == "kept") })
    );
}

#[test]
fn opens_custom_message_session_entry() {
    let temp_dir = tempfile::tempdir().expect("create temp dir");
    let path = temp_dir.path().join("custom-message.jsonl");
    fs::write(
        &path,
        concat!(
            "{\"type\":\"session\",\"version\":3,\"id\":\"custom-message-session\",\"timestamp\":\"2026-05-12T00:00:00.000Z\",\"cwd\":\"/tmp/pi-tree\"}\n",
            "{\"type\":\"custom_message\",\"id\":\"cm1\",\"parentId\":null,\"timestamp\":\"2026-05-12T00:00:01.000Z\",\"customType\":\"fixture\",\"content\":{\"ok\":true},\"details\":{\"note\":\"parsed only\"},\"display\":true}\n"
        ),
    )
    .expect("write custom message session");

    let store = SessionStore::open(&path).expect("open custom message fixture");

    assert_eq!(store.header().id, "custom-message-session");
    assert_eq!(store.entries().len(), 2);
    assert_eq!(store.last_entry_id(), Some("cm1"));
}

#[test]
fn append_helpers_write_expected_entry_variants() {
    let temp_dir = tempfile::tempdir().expect("create temp dir");
    let path = temp_dir.path().join("append-helpers.jsonl");
    let mut store =
        SessionStore::create(&path, session_header("append-helpers-session")).expect("create");

    store
        .append(SessionEntry::Message(message_entry(
            "root",
            None,
            user_message("root"),
        )))
        .expect("append root");
    store
        .append_branch_summary(BranchSummaryEntry {
            id: "bs1".into(),
            parent_id: Some("root".into()),
            timestamp: "2026-05-12T00:00:02.000Z".into(),
            from_id: "root".into(),
            summary: "Alternative branch context".into(),
            details: None,
            from_hook: None,
        })
        .expect("append branch summary");
    store
        .append_compaction(CompactionEntry {
            id: "c1".into(),
            parent_id: Some("bs1".into()),
            timestamp: "2026-05-12T00:00:03.000Z".into(),
            summary: "Compacted old context".into(),
            first_kept_entry_id: "root".into(),
            tokens_before: 1234,
            details: None,
            from_hook: None,
        })
        .expect("append compaction");
    store
        .append_label(LabelEntry {
            id: "l1".into(),
            parent_id: Some("c1".into()),
            timestamp: "2026-05-12T00:00:04.000Z".into(),
            target_id: "root".into(),
            label: Some("root request".into()),
        })
        .expect("append label");
    store
        .append_session_info_entry(SessionInfoEntry {
            id: "n1".into(),
            parent_id: Some("l1".into()),
            timestamp: "2026-05-12T00:00:05.000Z".into(),
            name: Some("Tree session".into()),
        })
        .expect("append session info");

    let reopened = SessionStore::open(&path).expect("reopen store");

    assert_eq!(
        reopened.entries(),
        &[
            SessionEntry::Session(session_header("append-helpers-session")),
            SessionEntry::Message(message_entry("root", None, user_message("root"))),
            SessionEntry::BranchSummary(BranchSummaryEntry {
                id: "bs1".into(),
                parent_id: Some("root".into()),
                timestamp: "2026-05-12T00:00:02.000Z".into(),
                from_id: "root".into(),
                summary: "Alternative branch context".into(),
                details: None,
                from_hook: None,
            }),
            SessionEntry::Compaction(CompactionEntry {
                id: "c1".into(),
                parent_id: Some("bs1".into()),
                timestamp: "2026-05-12T00:00:03.000Z".into(),
                summary: "Compacted old context".into(),
                first_kept_entry_id: "root".into(),
                tokens_before: 1234,
                details: None,
                from_hook: None,
            }),
            SessionEntry::Label(LabelEntry {
                id: "l1".into(),
                parent_id: Some("c1".into()),
                timestamp: "2026-05-12T00:00:04.000Z".into(),
                target_id: "root".into(),
                label: Some("root request".into()),
            }),
            SessionEntry::SessionInfo(SessionInfoEntry {
                id: "n1".into(),
                parent_id: Some("l1".into()),
                timestamp: "2026-05-12T00:00:05.000Z".into(),
                name: Some("Tree session".into()),
            }),
        ]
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
fn clone_branch_to_preserves_labels_for_cloned_branch_only() {
    let temp_dir = tempfile::tempdir().expect("create temp dir");
    let source_path = temp_dir.path().join("source.jsonl");
    let clone_path = temp_dir.path().join("clone.jsonl");
    fs::copy(
        "tests/fixtures/tree-compaction-ts-session.jsonl",
        &source_path,
    )
    .expect("copy");
    let source = SessionStore::open(&source_path).expect("open source");

    let clone = source
        .clone_branch_to("a1", &clone_path, session_header("session-clone"))
        .expect("clone branch");
    let reopened = SessionStore::open(&clone_path).expect("open clone");

    assert_eq!(clone.path(), clone_path.as_path());
    assert_eq!(
        reopened.entries(),
        &[
            SessionEntry::Session(session_header("session-clone")),
            SessionEntry::Message(MessageEntry {
                id: "u1".into(),
                parent_id: None,
                timestamp: "2026-05-12T00:00:01.000Z".into(),
                message: AiMessage::User(UserMessage {
                    content: UserContent::Text("start".into()),
                    timestamp: 1_778_515_201_000,
                }),
            }),
            SessionEntry::Message(MessageEntry {
                id: "a1".into(),
                parent_id: Some("u1".into()),
                timestamp: "2026-05-12T00:00:02.000Z".into(),
                message: AiMessage::Assistant(AssistantMessage {
                    content: vec![AssistantContentPart::Text {
                        text: "done".into(),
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
                    timestamp: 1_778_515_202_000,
                }),
            }),
            SessionEntry::Label(LabelEntry {
                id: "l1".into(),
                parent_id: Some("a1".into()),
                timestamp: "2026-05-12T00:00:03.000Z".into(),
                target_id: "u1".into(),
                label: Some("root request".into()),
            }),
        ]
    );
}

#[test]
fn clone_branch_to_skips_labels_outside_selected_branch() {
    let temp_dir = tempfile::tempdir().expect("create temp dir");
    let source_path = temp_dir.path().join("source-off-branch.jsonl");
    let clone_path = temp_dir.path().join("clone-off-branch.jsonl");
    let mut source =
        SessionStore::create(&source_path, session_header("session-off-branch")).expect("create");

    source
        .append(SessionEntry::Message(message_entry(
            "root",
            None,
            user_message("root"),
        )))
        .expect("append root");
    source
        .append(SessionEntry::Message(message_entry(
            "left",
            Some("root"),
            assistant_message("left"),
        )))
        .expect("append left");
    source
        .append_label(LabelEntry {
            id: "left-label".into(),
            parent_id: Some("left".into()),
            timestamp: "2026-05-12T00:00:03.000Z".into(),
            target_id: "root".into(),
            label: Some("left label".into()),
        })
        .expect("append left label");
    source
        .append(SessionEntry::Message(message_entry(
            "right",
            Some("root"),
            assistant_message("right"),
        )))
        .expect("append right");

    source
        .clone_branch_to("right", &clone_path, session_header("session-clone-right"))
        .expect("clone right branch");
    let reopened = SessionStore::open(&clone_path).expect("open clone");

    assert_eq!(
        reopened
            .entries()
            .iter()
            .filter_map(|entry| match entry {
                SessionEntry::Label(entry) => Some(entry.id.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>(),
        Vec::<&str>::new()
    );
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

    assert!(
        matches!(error, SessionError::BranchCycle { id } if id == "entry-a" || id == "entry-b")
    );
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
fn active_messages_errors_when_compaction_boundary_is_missing_on_active_branch() {
    let temp_dir = tempfile::tempdir().expect("create temp dir");
    let path = temp_dir.path().join("compaction-boundary-missing.jsonl");
    let mut store =
        SessionStore::create(&path, session_header("session-compaction-boundary")).expect("create");
    store
        .append(SessionEntry::Message(message_entry(
            "root",
            None,
            user_message("root"),
        )))
        .expect("append root");
    store
        .append_branch_summary(BranchSummaryEntry {
            id: "bs1".into(),
            parent_id: Some("root".into()),
            timestamp: "2026-05-12T00:00:02.000Z".into(),
            from_id: "root".into(),
            summary: "branch".into(),
            details: None,
            from_hook: None,
        })
        .expect("append branch summary");
    store
        .append(SessionEntry::Message(message_entry(
            "kept",
            Some("bs1"),
            user_message("kept"),
        )))
        .expect("append kept");
    store
        .append_compaction(CompactionEntry {
            id: "c1".into(),
            parent_id: Some("kept".into()),
            timestamp: "2026-05-12T00:00:03.000Z".into(),
            summary: "summary".into(),
            first_kept_entry_id: "off-branch".into(),
            tokens_before: 42,
            details: None,
            from_hook: None,
        })
        .expect("append compaction");
    store
        .append(SessionEntry::Message(message_entry(
            "leaf",
            Some("c1"),
            assistant_message("leaf"),
        )))
        .expect("append leaf");

    let error = store
        .active_messages()
        .expect_err("missing compaction boundary should fail");

    assert!(matches!(
        error,
        SessionError::CompactionBoundaryMissing {
            compaction_id,
            first_kept_entry_id
        } if compaction_id == "c1" && first_kept_entry_id == "off-branch"
    ));
}

#[test]
fn active_messages_skip_unsupported_custom_message_payloads() {
    let temp_dir = tempfile::tempdir().expect("create temp dir");
    let path = temp_dir.path().join("custom-message-unsupported.jsonl");
    let mut store =
        SessionStore::create(&path, session_header("session-custom-message-unsupported"))
            .expect("create");
    store
        .append(SessionEntry::Message(message_entry(
            "root",
            None,
            user_message("root"),
        )))
        .expect("append root");
    store
        .append(SessionEntry::CustomMessage(CustomMessageEntry {
            id: "cm1".into(),
            parent_id: Some("root".into()),
            timestamp: "2026-05-12T00:00:02.000Z".into(),
            custom_type: "fixture".into(),
            content: serde_json::json!({ "unsupported": true }),
            details: Some(serde_json::json!({ "note": "skip me" })),
            display: true,
        }))
        .expect("append custom message");
    store
        .append(SessionEntry::Message(message_entry(
            "leaf",
            Some("cm1"),
            assistant_message("leaf"),
        )))
        .expect("append leaf");

    let active_messages = store
        .active_messages()
        .expect("unsupported custom payload should be skipped");

    assert_eq!(
        active_messages,
        vec![user_message("root"), assistant_message("leaf")]
    );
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
fn builds_10000_entry_linear_tree_without_recursion_overflow() {
    let temp_dir = tempfile::tempdir().expect("create temp dir");
    let path = temp_dir.path().join("large-linear.jsonl");
    let mut store =
        SessionStore::create(&path, session_header("large-linear")).expect("create session");
    let mut parent_id = None;

    for index in 0..10_000 {
        let id = format!("n{index}");
        store
            .append(SessionEntry::Message(message_entry(
                &id,
                parent_id.as_deref(),
                user_message(&format!("message {index}")),
            )))
            .expect("append linear message");
        parent_id = Some(id);
    }

    let tree = store.session_tree().expect("build linear tree");

    assert_eq!(tree.nodes.len(), 10_000);
    assert_eq!(tree.roots, vec!["n0"]);
    assert_eq!(tree.active_leaf_id.as_deref(), Some("n9999"));
    assert_eq!(
        tree.nodes.iter().filter(|node| node.on_active_path).count(),
        10_000
    );
}

#[test]
fn builds_10000_entry_branchy_tree_and_marks_active_path() {
    let temp_dir = tempfile::tempdir().expect("create temp dir");
    let path = temp_dir.path().join("large-branchy.jsonl");
    let mut store =
        SessionStore::create(&path, session_header("large-branchy")).expect("create session");
    store
        .append(SessionEntry::Message(message_entry(
            "root",
            None,
            user_message("root"),
        )))
        .expect("append root");

    for branch in 0..100 {
        let mut parent_id = "root".to_owned();
        for depth in 0..100 {
            let id = format!("b{branch}-{depth}");
            store
                .append(SessionEntry::Message(message_entry(
                    &id,
                    Some(&parent_id),
                    user_message(&format!("branch {branch} depth {depth}")),
                )))
                .expect("append branch message");
            parent_id = id;
        }
    }

    let tree = store.session_tree().expect("build branchy tree");
    let root = tree
        .nodes
        .iter()
        .find(|node| node.entry_id == "root")
        .expect("root node exists");

    assert_eq!(tree.nodes.len(), 10_001);
    assert_eq!(tree.roots, vec!["root"]);
    assert_eq!(root.children.len(), 100);
    assert_eq!(tree.active_leaf_id.as_deref(), Some("b99-99"));
    assert_eq!(
        tree.nodes.iter().filter(|node| node.on_active_path).count(),
        101
    );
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

fn message_text_content(message: &AiMessage) -> Option<&str> {
    match message {
        AiMessage::User(user) => match &user.content {
            UserContent::Text(text) => Some(text.as_str()),
            UserContent::Parts(parts) => {
                if parts.len() != 1 {
                    return None;
                }

                match &parts[0] {
                    UserContentPart::Text { text, .. } => Some(text.as_str()),
                    UserContentPart::Image { .. } => None,
                }
            }
        },
        AiMessage::Assistant(_) | AiMessage::ToolResult(_) => None,
    }
}
