use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};

use pi_ai_types::{
    content::{AssistantContentPart, UserContent, UserContentPart},
    message::{AiMessage, AssistantMessage, UserMessage},
    model::{ProviderId, ThinkingLevel},
    stream::StopReason,
    usage::{Usage, UsageCost},
};
use pi_app_config::{AuthFile, PathEnv, SettingsFile};
use pi_app_core::{
    AppCoreError, CompactionSettings, CompactionSummarizer, CompactionSummaryRequest,
    CoreCompactionResult, CoreConfig, CoreConfigOptions, CoreMockArg, CoreSessionTreeRow,
    PreparedPromptRun, PromptRunOptions, SessionSelection, append_runtime_model_change,
    append_session_name, compact_session_with_summarizer, compact_store_with_summarizer,
    fork_session_from_entry, load_session_tree, prepare_prompt_run, switch_session_leaf,
};
use pi_session::{
    CompactionEntry, MessageEntry, SessionEntry, SessionHeader, SessionInfoEntry, SessionStore,
};

#[test]
fn list_session_tree_returns_rows_with_labels_and_active_path() {
    let fixture = SessionControlFixture::new();
    let session_path = fixture.copy_tree_fixture("tree-list.jsonl");
    let prepared = fixture.prepare_open_run(&session_path);

    let rows = load_session_tree(&prepared).expect("load session tree");

    assert_eq!(rows[0].entry_id, "u1");
    assert_eq!(rows[0].depth, 0);
    assert_eq!(rows[0].label.as_deref(), Some("root request"));
    assert!(rows[0].on_active_path);

    let inactive = find_row(&rows, "a1");
    assert_eq!(inactive.depth, 1);
    assert!(!inactive.on_active_path);

    let active_leaf = find_row(&rows, "x1");
    assert_eq!(active_leaf.depth, 6);
    assert!(active_leaf.on_active_path);
}

#[test]
fn switch_session_leaf_changes_active_branch_and_rebuilds_transcript_source() {
    let fixture = SessionControlFixture::new();
    let session_path = fixture.copy_tree_fixture("tree-switch.jsonl");
    let prepared = fixture.prepare_open_run(&session_path);

    let prepared =
        switch_session_leaf(&fixture.config(), prepared, "a1").expect("switch session leaf");

    assert_eq!(
        prepared.session_path.as_deref(),
        Some(session_path.as_path())
    );
    assert_eq!(prepared.runtime.session().leaf_id(), Some("a1"));
    assert_eq!(
        message_texts(
            &prepared
                .runtime
                .session()
                .active_messages()
                .expect("active messages")
        ),
        vec!["start", "done"]
    );

    let reopened = SessionStore::open(&session_path).expect("reopen switched session");
    assert_eq!(reopened.leaf_id(), Some("x1"));
}

#[test]
fn switched_run_tree_reflects_in_memory_active_path() {
    let fixture = SessionControlFixture::new();
    let session_path = fixture.copy_tree_fixture("tree-switch-visible.jsonl");
    let prepared = fixture.prepare_open_run(&session_path);
    let prepared =
        switch_session_leaf(&fixture.config(), prepared, "a1").expect("switch session leaf");

    let rows = load_session_tree(&prepared).expect("load switched tree");

    assert!(find_row(&rows, "a1").on_active_path);
    assert!(!find_row(&rows, "x1").on_active_path);
}

#[test]
fn append_session_name_after_switch_uses_switched_leaf_parent() {
    let fixture = SessionControlFixture::new();
    let session_path = fixture.copy_tree_fixture("tree-name-switched.jsonl");
    let prepared = fixture.prepare_open_run(&session_path);
    let mut prepared =
        switch_session_leaf(&fixture.config(), prepared, "a1").expect("switch session leaf");

    append_session_name(&mut prepared, "Renamed session").expect("append session name");

    let reopened = SessionStore::open(&session_path).expect("reopen renamed session");
    let last = reopened.entries().last().expect("session entry");

    assert!(matches!(
        last,
        SessionEntry::SessionInfo(SessionInfoEntry { name, parent_id, .. })
            if name.as_deref() == Some("Renamed session") && parent_id.as_deref() == Some("a1")
    ));
}

#[test]
fn append_model_change_after_switch_uses_switched_leaf_parent() {
    let fixture = SessionControlFixture::new();
    let session_path = fixture.copy_tree_fixture("tree-model-change-switched.jsonl");
    let prepared = fixture.prepare_open_run(&session_path);
    let mut prepared =
        switch_session_leaf(&fixture.config(), prepared, "a1").expect("switch session leaf");

    append_runtime_model_change(&mut prepared.runtime).expect("append model change");

    let reopened = SessionStore::open(&session_path).expect("reopen model-changed session");
    let last = reopened.entries().last().expect("model change entry");
    assert!(matches!(
        last,
        SessionEntry::ModelChange(entry) if entry.parent_id.as_deref() == Some("a1")
    ));
}

#[test]
fn switch_and_fork_preserve_original_run_configuration() {
    let fixture = SessionControlFixture::new();
    let session_path = fixture.copy_tree_fixture("tree-config.jsonl");
    let options = SessionControlFixture::non_default_open_options(&session_path);
    let prepared = fixture.prepare_run(options.clone());
    let original_system_prompt = prepared.system_prompt.clone();

    let switched =
        switch_session_leaf(&fixture.config(), prepared, "a1").expect("switch session leaf");
    assert_run_config(&switched, &original_system_prompt);

    let forked =
        fork_session_from_entry(&fixture.config(), switched, "a1").expect("fork from entry");

    assert_run_config(&forked, &original_system_prompt);
    assert_eq!(
        forked.runtime.session().header().parent_session.as_deref(),
        Some(session_path.to_string_lossy().as_ref())
    );
    assert_eq!(
        message_texts(
            &forked
                .runtime
                .session()
                .active_messages()
                .expect("fork active messages")
        ),
        vec!["start", "done"]
    );
}

#[test]
fn start_and_fork_session_control_paths_create_runtime_bundle_as_needed() {
    let fixture = SessionControlFixture::new();
    let started = fixture.prepare_run(PromptRunOptions {
        session_selection: SessionSelection::New,
        ..SessionControlFixture::base_options()
    });

    assert!(!started.ephemeral);
    assert!(started.session_path.is_some());
    assert!(!started.runtime.session().entries().is_empty());

    let session_path = fixture.copy_tree_fixture("tree-fork.jsonl");
    let prepared = fixture.prepare_open_run(&session_path);
    let forked =
        fork_session_from_entry(&fixture.config(), prepared, "a1").expect("fork from entry");

    let fork_path = forked.session_path.clone().expect("fork path");
    assert_ne!(fork_path, session_path);
    assert_eq!(
        message_texts(
            &forked
                .runtime
                .session()
                .active_messages()
                .expect("fork active messages")
        ),
        vec!["start", "done"]
    );
}

#[tokio::test]
async fn compact_session_with_fake_summarizer_appends_compaction_only_after_success() {
    let fixture = SessionControlFixture::new();
    let session_path = fixture.create_compactable_session("compact-success.jsonl");
    let before = fs::read(&session_path).expect("read session before compaction");
    let mut prepared = fixture.prepare_open_run(&session_path);
    let mut summarizer = FakeSummarizer::success("condensed summary");

    let result = compact_session_with_summarizer(
        &mut prepared,
        CompactionSettings {
            enabled: true,
            reserve_tokens: 1024,
            keep_recent_tokens: 5,
        },
        &mut summarizer,
    )
    .await
    .expect("compact session")
    .expect("compaction result");

    assert_eq!(
        result,
        CoreCompactionResult {
            entry_id: result.entry_id.clone(),
            summary: "condensed summary".into(),
            first_kept_entry_id: "u2".into(),
            tokens_before: result.tokens_before,
        }
    );
    assert_eq!(summarizer.requests.len(), 1);
    assert!(
        summarizer.requests[0]
            .conversation
            .contains("turn one request with context")
    );
    assert_eq!(summarizer.requests[0].previous_summary, None);
    assert_eq!(summarizer.requests[0].turn_prefix_conversation, "");
    assert!(!summarizer.requests[0].is_split_turn);
    assert!(summarizer.requests[0].file_ops.read_files.is_empty());
    assert!(summarizer.requests[0].file_ops.modified_files.is_empty());
    assert!(
        fs::read(&session_path)
            .expect("read session after compaction")
            .len()
            > before.len()
    );

    let reopened = SessionStore::open(&session_path).expect("reopen compacted session");
    assert!(matches!(
        reopened.entries().last(),
        Some(SessionEntry::Compaction(CompactionEntry { summary, first_kept_entry_id, .. }))
            if summary == "condensed summary" && first_kept_entry_id == "u2"
    ));
}

#[tokio::test]
async fn compact_store_with_fake_summarizer_appends_without_prepared_run() {
    let fixture = SessionControlFixture::new();
    let session_path = fixture.create_compactable_session("compact-store-success.jsonl");
    let mut store = SessionStore::open(&session_path).expect("open compactable session");
    let mut summarizer = FakeSummarizer::success("store summary");

    let result = compact_store_with_summarizer(
        &mut store,
        CompactionSettings {
            enabled: true,
            reserve_tokens: 1024,
            keep_recent_tokens: 5,
        },
        &mut summarizer,
    )
    .await
    .expect("compact store")
    .expect("compaction result");

    assert_eq!(result.summary, "store summary");
    let reopened = SessionStore::open(&session_path).expect("reopen compacted session");
    assert!(matches!(
        reopened.entries().last(),
        Some(SessionEntry::Compaction(CompactionEntry { summary, .. }))
            if summary == "store summary"
    ));
}

#[tokio::test]
async fn failed_fake_summary_leaves_session_bytes_unchanged() {
    let fixture = SessionControlFixture::new();
    let session_path = fixture.create_compactable_session("compact-failure.jsonl");
    let before = fs::read(&session_path).expect("read session before compaction");
    let mut prepared = fixture.prepare_open_run(&session_path);
    let mut summarizer = FakeSummarizer::failure("fake summary failure");

    let err = compact_session_with_summarizer(
        &mut prepared,
        CompactionSettings {
            enabled: true,
            reserve_tokens: 1024,
            keep_recent_tokens: 5,
        },
        &mut summarizer,
    )
    .await
    .expect_err("compaction should fail");

    assert!(err.to_string().contains("fake summary failure"));
    assert_eq!(
        fs::read(&session_path).expect("read session after failure"),
        before
    );
    let reopened = SessionStore::open(&session_path).expect("reopen failed compaction session");
    assert!(!matches!(
        reopened.entries().last(),
        Some(SessionEntry::Compaction(_))
    ));
}

fn assert_run_config(prepared: &PreparedPromptRun, expected_system_prompt: &str) {
    assert_eq!(
        prepared.runtime.model().provider,
        ProviderId("openai-text".into())
    );
    assert_eq!(prepared.runtime.model().id, "openai-text");
    assert!(prepared.tool_names.is_empty());
    assert_eq!(prepared.system_prompt, expected_system_prompt);
    assert_eq!(
        prepared.runtime.system_prompt(),
        Some(expected_system_prompt)
    );
    assert_eq!(prepared.runtime.thinking_level(), ThinkingLevel::Off);
}

fn find_row<'a>(rows: &'a [CoreSessionTreeRow], entry_id: &str) -> &'a CoreSessionTreeRow {
    rows.iter()
        .find(|row| row.entry_id == entry_id)
        .expect("tree row")
}

fn message_texts(messages: &[AiMessage]) -> Vec<String> {
    messages
        .iter()
        .map(|message| match message {
            AiMessage::User(UserMessage { content, .. }) => match content {
                UserContent::Text(text) => text.clone(),
                UserContent::Parts(parts) => parts
                    .iter()
                    .filter_map(|part| match part {
                        UserContentPart::Text { text, .. } => Some(text.as_str()),
                        UserContentPart::Image { .. } => None,
                    })
                    .collect::<Vec<_>>()
                    .join(""),
            },
            AiMessage::Assistant(assistant) => assistant
                .content
                .iter()
                .filter_map(|part| match part {
                    AssistantContentPart::Text { text, .. } => Some(text.as_str()),
                    AssistantContentPart::Thinking { .. } | AssistantContentPart::ToolCall(_) => {
                        None
                    }
                })
                .collect::<Vec<_>>()
                .join(""),
            AiMessage::ToolResult(_) => "tool-result".into(),
        })
        .collect()
}

struct SessionControlFixture {
    temp: tempfile::TempDir,
}

impl SessionControlFixture {
    fn new() -> Self {
        let temp = tempfile::tempdir().expect("create temp dir");
        fs::create_dir(temp.path().join("agent")).expect("create agent dir");
        fs::create_dir(temp.path().join("project")).expect("create project dir");
        AuthFile::save_openai_api_key(
            temp.path().join("agent").join("auth.json"),
            "sk-test-key",
            None,
        )
        .expect("save auth");
        SettingsFile::update_defaults(
            temp.path().join("agent").join("settings.json"),
            Some("openai"),
            Some("gpt-5"),
        )
        .expect("write settings");

        Self { temp }
    }

    fn config(&self) -> CoreConfig {
        CoreConfig::load(CoreConfigOptions {
            cwd: Some(self.temp.path().join("project")),
            session_dir: None,
            path_env: PathEnv::from_map([
                ("HOME", self.temp.path().to_string_lossy()),
                (
                    "PI_CODING_AGENT_DIR",
                    self.temp.path().join("agent").to_string_lossy(),
                ),
            ]),
        })
        .expect("load config")
    }

    fn base_options() -> PromptRunOptions {
        PromptRunOptions {
            provider: None,
            mock: Some(CoreMockArg::OpenAiText),
            model: None,
            session_selection: SessionSelection::New,
            no_context_files: true,
            no_tools: false,
            no_builtin_tools: false,
            tool_allowlist: None,
            system_prompt: None,
            append_system_prompt: Vec::new(),
            thinking_level: ThinkingLevel::Medium,
        }
    }

    fn non_default_open_options(session_path: &Path) -> PromptRunOptions {
        PromptRunOptions {
            no_context_files: true,
            no_tools: true,
            system_prompt: Some("Custom system prompt".into()),
            append_system_prompt: vec!["Additional instruction".into()],
            thinking_level: ThinkingLevel::Off,
            session_selection: SessionSelection::Open(session_path.to_string_lossy().into_owned()),
            ..Self::base_options()
        }
    }

    fn prepare_run(&self, options: PromptRunOptions) -> PreparedPromptRun {
        prepare_prompt_run(&self.config(), options, &BTreeMap::<String, String>::new())
            .expect("prepare run")
    }

    fn prepare_open_run(&self, session_path: &Path) -> PreparedPromptRun {
        self.prepare_run(PromptRunOptions {
            session_selection: SessionSelection::Open(session_path.to_string_lossy().into_owned()),
            ..Self::base_options()
        })
    }

    fn copy_tree_fixture(&self, name: &str) -> PathBuf {
        let config = self.config();
        fs::create_dir_all(&config.session_dir).expect("create session dir");
        let source = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../pi-session/tests/fixtures/tree-compaction-ts-session.jsonl");
        let destination = config.session_dir.join(name);
        fs::copy(source, &destination).expect("copy tree fixture");
        destination
    }

    fn create_compactable_session(&self, name: &str) -> PathBuf {
        let config = self.config();
        fs::create_dir_all(&config.session_dir).expect("create session dir");
        let path = config.session_dir.join(name);
        let mut store = SessionStore::create(&path, session_header("session-compaction"))
            .expect("create compactable session");
        store
            .append(SessionEntry::Message(message_entry(
                "u1",
                None,
                user_message("turn one request with context"),
            )))
            .expect("append u1");
        store
            .append(SessionEntry::Message(message_entry(
                "a1",
                Some("u1"),
                assistant_message("turn one reply"),
            )))
            .expect("append a1");
        store
            .append(SessionEntry::Message(message_entry(
                "u2",
                Some("a1"),
                user_message("keep this request"),
            )))
            .expect("append u2");
        store
            .append(SessionEntry::Message(message_entry(
                "a2",
                Some("u2"),
                assistant_message("keep"),
            )))
            .expect("append a2");
        path
    }
}

struct FakeSummarizer {
    outcome: FakeSummaryOutcome,
    requests: Vec<CompactionSummaryRequest>,
}

impl FakeSummarizer {
    fn success(summary: &str) -> Self {
        Self {
            outcome: FakeSummaryOutcome::Success(summary.into()),
            requests: Vec::new(),
        }
    }

    fn failure(message: &str) -> Self {
        Self {
            outcome: FakeSummaryOutcome::Failure(message.into()),
            requests: Vec::new(),
        }
    }
}

#[async_trait::async_trait]
impl CompactionSummarizer for FakeSummarizer {
    async fn summarize(
        &mut self,
        request: CompactionSummaryRequest,
    ) -> Result<String, AppCoreError> {
        self.requests.push(request);
        match &self.outcome {
            FakeSummaryOutcome::Success(summary) => Ok(summary.clone()),
            FakeSummaryOutcome::Failure(message) => {
                Err(AppCoreError::Io(io::Error::other(message.clone())))
            }
        }
    }
}

enum FakeSummaryOutcome {
    Success(String),
    Failure(String),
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
        content: UserContent::Text(text.into()),
        timestamp: 1,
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
        timestamp: 2,
    })
}
