# Rust Session Tree, Slash Control, and Compaction Foundation Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add Rust-native session tree navigation, branch/fork controls, manual compaction, and a minimal slash command control surface without TypeScript fallback.

**Architecture:** Extend durable session semantics first in `pi-session`, expose product operations through `pi-app-core`, add typed RPC coverage for non-TUI clients, then wire the Rust TUI through slash commands and selectors. Compaction is manual-only in this phase, uses fake summarizers in default tests, and appends TypeScript-compatible JSONL entries only after successful summary generation.

**Tech Stack:** Rust 2024, `serde_json`, `tokio`, `mpsc`, `ratatui`, `crossterm`, `pi-session`, `pi-app-core`, `pi-agent-runtime`, `pi-ai-test-support`, `pi-rpc`, `pi-headless`, `pi-tui`, existing OpenAI provider abstractions.

---

## Source Mapping Rule

Read these files before implementation:

- `docs/superpowers/specs/2026-05-12-rust-session-tree-compaction-control-design.md`
- `crates/pi-session/src/types.rs`
- `crates/pi-session/src/store.rs`
- `crates/pi-session/src/tree.rs`
- `crates/pi-session/src/error.rs`
- `crates/pi-session/tests/jsonl_store.rs`
- `crates/pi-app-core/src/session.rs`
- `crates/pi-app-core/src/prompt_run.rs`
- `crates/pi-app-core/src/runtime_factory.rs`
- `crates/pi-app-core/src/system_prompt.rs`
- `crates/pi-app-core/src/error.rs`
- `crates/pi-rpc/src/types.rs`
- `crates/pi-rpc/src/handler.rs`
- `crates/pi-rpc/tests/protocol.rs`
- `crates/pi-headless/src/rpc_loop.rs`
- `crates/pi-headless/tests/rpc_loop.rs`
- `crates/pi-tui/src/app.rs`
- `crates/pi-tui/src/event_loop.rs`
- `crates/pi-tui/src/lib.rs`
- `crates/pi-tui/src/runtime_task.rs`
- `crates/pi-tui/src/selector.rs`
- `crates/pi-tui/src/view.rs`
- `crates/pi-tui/tests/event_loop.rs`
- `crates/pi-tui/tests/perf.rs`
- `packages/coding-agent/src/core/session-manager.ts`
- `packages/coding-agent/src/core/compaction/compaction.ts`
- `packages/coding-agent/src/core/compaction/utils.ts`
- `packages/coding-agent/src/core/slash-commands.ts`
- `packages/coding-agent/src/modes/interactive/components/tree-selector.ts`
- `packages/coding-agent/src/modes/interactive/interactive-mode.ts`

Reference only, do not port in this phase:

- TypeScript editor and autocomplete internals.
- TypeScript extension runtime, custom renderers, custom editor, extension tools, and event hooks.
- HTML export, gist sharing, clipboard integration, image paste/rendering, and theme/settings editors.
- Multi-provider `packages/ai` migration.

## Scope Decisions

- Implement Phase 5E only.
- Manual `/compact` only. Do not enable automatic compaction after every prompt.
- Expose session tree and compact controls through RPC and TUI. Do not add broad extra CLI flags unless a task explicitly calls for a minimal smoke surface.
- Support `custom` and `custom_message` session entries only as compatibility data. Plain text `custom_message` may be represented in context; image or structured extension payloads must be skipped with a diagnostic.
- Support branch summary entry data shape, but defer automatic LLM-generated branch summaries.
- Keep all default tests local, deterministic, and token-free.
- Do not modify `packages/*`.
- Do not add TypeScript fallback, bridge, shell-out, or Node path.
- Do not run `npm run dev`, `npm run build`, or `npm test`.
- After code changes, run `npm run check` before final handoff.
- Do not commit unless the coordinator or user explicitly asks. Subagents must report changed files instead of committing.

## File Structure

Create:

- `crates/pi-session/tests/fixtures/tree-compaction-ts-session.jsonl`: TypeScript-compatible fixture covering branches, labels, branch summaries, compaction, and session info.
- `crates/pi-app-core/src/compaction.rs`: deterministic compaction preparation, token estimates, conversation serialization, summary prompt data, and fake-summary-friendly execution traits.
- `crates/pi-app-core/src/session_control.rs`: reusable session tree, switch, fork, new, name, and compact orchestration APIs.
- `crates/pi-app-core/tests/compaction.rs`: compaction preparation and fake summarizer tests.
- `crates/pi-app-core/tests/session_control.rs`: core session control tests.
- `crates/pi-tui/src/slash.rs`: minimal slash parser and command enum.
- `crates/pi-tui/src/tree_view.rs`: TUI tree selector row model and labels.
- `crates/pi-tui/tests/slash.rs`: slash parser tests.

Modify:

- `crates/pi-session/src/types.rs`: add supported tree/compaction entry variants and raw compatibility variants.
- `crates/pi-session/src/store.rs`: append APIs, branch cloning, active context helpers, current leaf control.
- `crates/pi-session/src/tree.rs`: iterative tree build, labels, active path, branch validation, compaction-aware context.
- `crates/pi-session/src/error.rs`: typed tree and compaction-related session errors.
- `crates/pi-session/src/lib.rs`: export new APIs.
- `crates/pi-session/tests/jsonl_store.rs`: fixture compatibility, tree, labels, append, clone tests.
- `crates/pi-app-config/src/settings.rs`: narrow `compaction` settings read support if not already present.
- `crates/pi-app-core/src/lib.rs`: export `compaction` and `session_control`.
- `crates/pi-app-core/src/error.rs`: map typed compaction/session control errors.
- `crates/pi-app-core/src/prompt_run.rs`: use compaction-aware active context via `pi-session`.
- `crates/pi-rpc/src/types.rs`: add session tree, switch leaf, compact commands and responses.
- `crates/pi-rpc/src/handler.rs`: route new commands.
- `crates/pi-rpc/tests/protocol.rs`: protocol roundtrip and handler tests.
- `crates/pi-headless/src/rpc_loop.rs`: route new RPC commands through runtime/session state.
- `crates/pi-headless/tests/rpc_loop.rs`: command-level integration tests.
- `crates/pi-tui/src/app.rs`: add tree selector command/state and compaction status state.
- `crates/pi-tui/src/event_loop.rs`: route slash commands and idle-only session control APIs.
- `crates/pi-tui/src/lib.rs`: submit slash commands before prompts, non-blocking compaction task wiring.
- `crates/pi-tui/src/runtime_task.rs`: optionally generalize or add compaction task messages.
- `crates/pi-tui/src/view.rs`: render tree selector and compaction statuses.
- `crates/pi-tui/src/error.rs`: slash/session/compaction error variants.
- `crates/pi-tui/tests/app.rs`: state and command tests.
- `crates/pi-tui/tests/event_loop.rs`: TUI integration tests.
- `crates/pi-tui/tests/view.rs`: tree selector render tests.
- `crates/pi-tui/tests/perf.rs`: tree and compaction preparation performance tests.
- `Cargo.lock`: only if a dependency is truly required. Prefer no new dependencies.

Do not modify:

- `packages/*`
- `packages/ai/src/models.generated.ts`
- Existing release changelogs unless the coordinator explicitly asks for release documentation.

## Reviewer Gates

Reject the implementation if:

- TypeScript production paths, Node bridges, shell-out bridges, or package fallbacks are introduced.
- Session switching, compaction, fork, new session, or naming can happen while a prompt or compaction task is running.
- Session files are destructively rewritten instead of append-only mutation, except when creating a new cloned session file.
- Compaction appends a `compaction` entry before summary generation succeeds.
- Failure paths clear prompt input, mutate transcript, replace runtime, or partially append session entries.
- Tree building uses recursive traversal that can overflow on deep sessions.
- Tree rendering repeatedly scans the full session for every row.
- Default tests require network, real provider keys, paid tokens, or environment secrets.
- Slash commands bypass typed command dispatch and hardcode key checks.
- Raw provider secrets appear in errors, debug output, rendered buffers, snapshots, or logs.
- `npm run check` is omitted from final verification after code changes.

After each task, implementer must report:

- exact files changed,
- test commands and summarized output,
- whether TypeScript fixture compatibility was added or updated,
- whether any security or secret-leak assertion was added,
- any deviation from this plan.

---

## Task 0: Audit Current Boundaries

**Files:**

- Read: `docs/superpowers/specs/2026-05-12-rust-session-tree-compaction-control-design.md`
- Read: `crates/pi-session/src/types.rs`
- Read: `crates/pi-session/src/store.rs`
- Read: `crates/pi-session/src/tree.rs`
- Read: `crates/pi-app-core/src/prompt_run.rs`
- Read: `crates/pi-tui/src/event_loop.rs`
- Read: `packages/coding-agent/src/core/session-manager.ts`
- Read: `packages/coding-agent/src/core/compaction/compaction.ts`

- [ ] **Step 1: Confirm current Rust entry coverage**

Record that `SessionEntry` currently supports only `session`, `message`, `model_change`, `thinking_level_change`, and `session_info`.

- [ ] **Step 2: Confirm active context path**

Record where `AgentRuntime` calls `SessionStore::active_messages()` and where `active_messages()` delegates to tree helpers.

- [ ] **Step 3: Confirm TUI submit path**

Record where prompt input is submitted and where slash parsing must intercept before prompt execution.

- [ ] **Step 4: Confirm TS reference semantics**

Record the TypeScript entry shapes for `compaction`, `branch_summary`, `label`, `custom`, and `custom_message`.

Reviewer check:

- The implementer identified exact files and functions before editing.

---

## Task 1: Extend `pi-session` Entry Types And Fixture Compatibility

**Files:**

- Create: `crates/pi-session/tests/fixtures/tree-compaction-ts-session.jsonl`
- Modify: `crates/pi-session/src/types.rs`
- Modify: `crates/pi-session/src/error.rs`
- Modify: `crates/pi-session/src/store.rs`
- Modify: `crates/pi-session/tests/jsonl_store.rs`

- [ ] **Step 1: Add failing fixture test**

Add a TypeScript-compatible fixture with this shape:

```jsonl
{"type":"session","version":3,"id":"session-tree-compaction","timestamp":"2026-05-12T00:00:00.000Z","cwd":"/tmp/pi-tree"}
{"type":"message","id":"u1","parentId":null,"timestamp":"2026-05-12T00:00:01.000Z","message":{"role":"user","content":"start","timestamp":1778515201000}}
{"type":"message","id":"a1","parentId":"u1","timestamp":"2026-05-12T00:00:02.000Z","message":{"role":"assistant","content":[{"type":"text","text":"done"}],"stopReason":"stop","timestamp":1778515202000}}
{"type":"label","id":"l1","parentId":"a1","timestamp":"2026-05-12T00:00:03.000Z","targetId":"u1","label":"root request"}
{"type":"branch_summary","id":"bs1","parentId":"u1","timestamp":"2026-05-12T00:00:04.000Z","fromId":"u1","summary":"Alternative branch context"}
{"type":"message","id":"u2","parentId":"bs1","timestamp":"2026-05-12T00:00:05.000Z","message":{"role":"user","content":"continue branch","timestamp":1778515205000}}
{"type":"compaction","id":"c1","parentId":"u2","timestamp":"2026-05-12T00:00:06.000Z","summary":"Compacted old context","firstKeptEntryId":"u2","tokensBefore":1234,"details":{"readFiles":["README.md"],"modifiedFiles":["src/lib.rs"]}}
{"type":"message","id":"a2","parentId":"c1","timestamp":"2026-05-12T00:00:07.000Z","message":{"role":"assistant","content":[{"type":"text","text":"branch done"}],"stopReason":"stop","timestamp":1778515207000}}
{"type":"session_info","id":"n1","parentId":"a2","timestamp":"2026-05-12T00:00:08.000Z","name":"Tree session"}
{"type":"custom","id":"x1","parentId":"n1","timestamp":"2026-05-12T00:00:09.000Z","customType":"fixture","data":{"ok":true}}
```

Add test:

```rust
#[test]
fn opens_typescript_tree_compaction_fixture() {
    let store = SessionStore::open("tests/fixtures/tree-compaction-ts-session.jsonl")
        .expect("open fixture");

    assert_eq!(store.header().id, "session-tree-compaction");
    assert_eq!(store.entries().len(), 10);
    assert_eq!(store.last_entry_id(), Some("x1"));
}
```

- [ ] **Step 2: Run failing test**

Run:

```bash
cargo test -p pi-session opens_typescript_tree_compaction_fixture
```

Expected: FAIL because new entry variants do not exist.

- [ ] **Step 3: Add entry structs and enum variants**

Add structs:

```rust
pub struct CompactionEntry {
    pub id: String,
    pub parent_id: Option<String>,
    pub timestamp: String,
    pub summary: String,
    pub first_kept_entry_id: String,
    pub tokens_before: u64,
    pub details: Option<serde_json::Value>,
    pub from_hook: Option<bool>,
}

pub struct BranchSummaryEntry {
    pub id: String,
    pub parent_id: Option<String>,
    pub timestamp: String,
    pub from_id: String,
    pub summary: String,
    pub details: Option<serde_json::Value>,
    pub from_hook: Option<bool>,
}

pub struct LabelEntry {
    pub id: String,
    pub parent_id: Option<String>,
    pub timestamp: String,
    pub target_id: String,
    pub label: Option<String>,
}

pub struct CustomEntry {
    pub id: String,
    pub parent_id: Option<String>,
    pub timestamp: String,
    pub custom_type: String,
    pub data: Option<serde_json::Value>,
}

pub struct CustomMessageEntry {
    pub id: String,
    pub parent_id: Option<String>,
    pub timestamp: String,
    pub custom_type: String,
    pub content: serde_json::Value,
    pub details: Option<serde_json::Value>,
    pub display: bool,
}
```

Use serde renames for `parentId`, `firstKeptEntryId`, `tokensBefore`, `fromId`, `fromHook`, `targetId`, and `customType`.

- [ ] **Step 4: Add append helpers**

In `SessionStore`, add:

```rust
pub fn append_compaction(&mut self, entry: CompactionEntry) -> Result<(), SessionError>
pub fn append_branch_summary(&mut self, entry: BranchSummaryEntry) -> Result<(), SessionError>
pub fn append_label(&mut self, entry: LabelEntry) -> Result<(), SessionError>
pub fn append_session_info_entry(&mut self, entry: SessionInfoEntry) -> Result<(), SessionError>
```

These may call `append(SessionEntry::...)` internally.

- [ ] **Step 5: Run test**

Run:

```bash
cargo test -p pi-session opens_typescript_tree_compaction_fixture
```

Expected: PASS.

Reviewer check:

- Wire field names match TypeScript JSONL exactly.
- `custom` and `custom_message` are parsed without executing anything.

---

## Task 2: Add Iterative Tree, Labels, Active Path, And Branch Control

**Files:**

- Modify: `crates/pi-session/src/tree.rs`
- Modify: `crates/pi-session/src/store.rs`
- Modify: `crates/pi-session/src/error.rs`
- Modify: `crates/pi-session/src/lib.rs`
- Modify: `crates/pi-session/tests/jsonl_store.rs`

- [ ] **Step 1: Write failing tree tests**

Add tests:

```rust
#[test]
fn tree_includes_labels_and_active_path() {
    let store = SessionStore::open("tests/fixtures/tree-compaction-ts-session.jsonl").unwrap();
    let tree = store.session_tree().unwrap();

    assert!(tree.nodes.iter().any(|node| {
        node.entry_id == "u1" && node.label.as_deref() == Some("root request")
    }));
    assert!(tree.nodes.iter().any(|node| node.entry_id == "a2" && node.on_active_path));
}

#[test]
fn switch_leaf_changes_active_branch_without_rewriting_file() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("session.jsonl");
    std::fs::copy("tests/fixtures/tree-compaction-ts-session.jsonl", &path).unwrap();
    let before = std::fs::read_to_string(&path).unwrap();
    let mut store = SessionStore::open(&path).unwrap();

    store.switch_leaf("a1").unwrap();

    assert_eq!(store.last_entry_id(), Some("a1"));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), before);
}
```

- [ ] **Step 2: Run failing tests**

Run:

```bash
cargo test -p pi-session tree_includes_labels_and_active_path switch_leaf_changes_active_branch_without_rewriting_file
```

Expected: FAIL because APIs do not exist.

- [ ] **Step 3: Implement tree structs**

Add exported structs:

```rust
pub struct SessionTree {
    pub nodes: Vec<SessionTreeNode>,
    pub roots: Vec<String>,
    pub active_leaf_id: Option<String>,
}

pub struct SessionTreeNode {
    pub entry_id: String,
    pub parent_id: Option<String>,
    pub children: Vec<String>,
    pub entry_type: SessionTreeEntryType,
    pub label: Option<String>,
    pub label_timestamp: Option<String>,
    pub on_active_path: bool,
    pub timestamp: String,
}
```

Use a flat node vector plus child ids to avoid recursive ownership and deep recursion.

- [ ] **Step 4: Implement validation helpers**

Add iterative map-based helpers:

- duplicate id detection,
- missing parent detection for active paths,
- cycle detection,
- label resolution by latest `LabelEntry`,
- active path marking.

- [ ] **Step 5: Implement leaf control**

Add:

```rust
pub fn leaf_id(&self) -> Option<&str>
pub fn switch_leaf(&mut self, entry_id: &str) -> Result<(), SessionError>
pub fn reset_leaf(&mut self)
pub fn entry(&self, entry_id: &str) -> Option<&SessionEntry>
pub fn session_tree(&self) -> Result<SessionTree, SessionError>
pub fn branch_entries_from(&self, leaf_id: Option<&str>) -> Result<Vec<SessionEntry>, SessionError>
```

`switch_leaf` mutates only in-memory leaf state. It must not append or rewrite the file.

- [ ] **Step 6: Add branch clone with labels**

Add or extend:

```rust
pub fn clone_branch_to(
    &self,
    leaf_id: &str,
    path: impl AsRef<Path>,
    header: SessionHeader,
) -> Result<Self, SessionError>
```

The new session file contains header, active branch entries excluding unrelated branches, and label entries for targets on that branch.

- [ ] **Step 7: Run full `pi-session` tests**

Run:

```bash
cargo test -p pi-session
```

Expected: PASS.

Reviewer check:

- Tree building is iterative.
- Switching leaf is append-free and rewrite-free.
- Branch clone preserves labels only for cloned entries.

---

## Task 3: Add Compaction-Aware Active Context In `pi-session`

**Files:**

- Modify: `crates/pi-session/src/tree.rs`
- Modify: `crates/pi-session/src/store.rs`
- Modify: `crates/pi-session/tests/jsonl_store.rs`

- [ ] **Step 1: Write failing context tests**

Add tests:

```rust
#[test]
fn active_messages_include_compaction_summary_and_kept_messages() {
    let store = SessionStore::open("tests/fixtures/tree-compaction-ts-session.jsonl").unwrap();
    let messages = store.active_messages().unwrap();

    assert!(messages.iter().any(|message| {
        matches!(message, AiMessage::User(user) if user.text_content().contains("Compacted old context"))
    }));
    assert!(messages.iter().any(|message| {
        matches!(message, AiMessage::User(user) if user.text_content().contains("continue branch"))
    }));
    assert!(!messages.iter().any(|message| {
        matches!(message, AiMessage::User(user) if user.text_content() == "start")
    }));
}

#[test]
fn branch_summary_contributes_context_message() {
    let store = SessionStore::open("tests/fixtures/tree-compaction-ts-session.jsonl").unwrap();
    let messages = store.active_messages().unwrap();

    assert!(messages.iter().any(|message| {
        matches!(message, AiMessage::User(user) if user.text_content().contains("Alternative branch context"))
    }));
}
```

If `text_content()` does not exist, add a small test helper that extracts text from `AiMessage`.

- [ ] **Step 2: Run failing tests**

Run:

```bash
cargo test -p pi-session active_messages_include_compaction_summary_and_kept_messages branch_summary_contributes_context_message
```

Expected: FAIL because active context ignores the new entries.

- [ ] **Step 3: Implement synthetic context messages**

Create internal helpers that convert:

- `BranchSummaryEntry` to a user/context message with stable text.
- `CompactionEntry` to a user/context message with stable text including `tokensBefore`.
- plain text `CustomMessageEntry` to a user/context message only if content is a string or text-only array.

Do not include `custom`, `label`, or `session_info` in context.

- [ ] **Step 4: Implement compaction boundary semantics**

When an active branch contains the latest `compaction` entry:

- include that compaction summary,
- find `firstKeptEntryId` in the active branch,
- include entries from `firstKeptEntryId` forward,
- do not include older summarized messages.

Return a typed session error if `firstKeptEntryId` is not on the active branch.

- [ ] **Step 5: Run full `pi-session` tests**

Run:

```bash
cargo test -p pi-session
```

Expected: PASS.

Reviewer check:

- Compaction does not duplicate summarized history.
- Unsupported extension payloads do not crash normal supported sessions.

---

## Task 4: Add Compaction Preparation In `pi-app-core`

**Files:**

- Create: `crates/pi-app-core/src/compaction.rs`
- Create: `crates/pi-app-core/tests/compaction.rs`
- Modify: `crates/pi-app-core/src/lib.rs`
- Modify: `crates/pi-app-core/src/error.rs`
- Modify: `crates/pi-app-config/src/settings.rs`
- Modify: `crates/pi-app-config/tests/settings.rs`

- [ ] **Step 1: Add failing settings tests**

Add test for narrow compaction settings read:

```rust
#[test]
fn loads_compaction_settings_subset() {
    let temp = tempfile::tempdir().unwrap();
    let settings_path = temp.path().join("settings.json");
    std::fs::write(
        &settings_path,
        r#"{"compaction":{"enabled":false,"reserveTokens":1000,"keepRecentTokens":2000}}"#,
    )
    .unwrap();

    let loaded = SettingsFile::load(&settings_path).unwrap();

    assert_eq!(loaded.headless.compaction.enabled, Some(false));
    assert_eq!(loaded.headless.compaction.reserve_tokens, Some(1000));
    assert_eq!(loaded.headless.compaction.keep_recent_tokens, Some(2000));
}
```

- [ ] **Step 2: Run failing settings test**

Run:

```bash
cargo test -p pi-app-config loads_compaction_settings_subset
```

Expected: FAIL because compaction settings are not modeled.

- [ ] **Step 3: Add compaction settings subset**

Add:

```rust
pub struct CompactionSettingsFile {
    pub enabled: Option<bool>,
    pub reserve_tokens: Option<u64>,
    pub keep_recent_tokens: Option<u64>,
}
```

Expose normalized defaults from `pi-app-core`, not `pi-app-config`.

- [ ] **Step 4: Add failing compaction preparation tests**

In `crates/pi-app-core/tests/compaction.rs`, build session stores in temp files and test:

- no previous compaction,
- previous compaction update,
- split-turn detection,
- compaction unnecessary when leaf is compaction,
- large branch preparation stays deterministic.

Example:

```rust
#[test]
fn prepare_compaction_uses_previous_summary_and_keeps_recent_messages() {
    let store = SessionStore::open("../pi-session/tests/fixtures/tree-compaction-ts-session.jsonl")
        .unwrap();
    let prep = prepare_compaction(store.active_branch_entries().unwrap(), CompactionSettings::default())
        .unwrap()
        .expect("should prepare");

    assert_eq!(prep.previous_summary.as_deref(), Some("Compacted old context"));
    assert_eq!(prep.first_kept_entry_id, "u2");
    assert!(prep.tokens_before > 0);
}
```

- [ ] **Step 5: Run failing compaction tests**

Run:

```bash
cargo test -p pi-app-core --test compaction
```

Expected: FAIL because compaction module does not exist.

- [ ] **Step 6: Implement compaction data types**

Add:

```rust
pub struct CompactionSettings {
    pub enabled: bool,
    pub reserve_tokens: u64,
    pub keep_recent_tokens: u64,
}

pub struct CompactionPreparation {
    pub first_kept_entry_id: String,
    pub messages_to_summarize: Vec<AiMessage>,
    pub turn_prefix_messages: Vec<AiMessage>,
    pub is_split_turn: bool,
    pub tokens_before: u64,
    pub previous_summary: Option<String>,
    pub file_ops: CompactionFileOps,
    pub settings: CompactionSettings,
}
```

- [ ] **Step 7: Implement deterministic helpers**

Implement:

- `estimate_tokens(&AiMessage) -> u64`,
- `estimate_context_tokens(&[AiMessage]) -> u64`,
- `find_cut_point(...)`,
- `prepare_compaction(...)`,
- conversation serialization for summarization prompt,
- file operation extraction from known Rust tool calls/results where possible.

Use chars-over-4 and avoid provider tokenization.

- [ ] **Step 8: Run tests**

Run:

```bash
cargo test -p pi-app-config
cargo test -p pi-app-core --test compaction
```

Expected: PASS.

Reviewer check:

- Compaction preparation is provider-free and deterministic.
- Settings support is narrow and does not become a full settings editor.

---

## Task 5: Add Core Session Control And Fake Summarizer Compaction Execution

**Files:**

- Create: `crates/pi-app-core/src/session_control.rs`
- Create: `crates/pi-app-core/tests/session_control.rs`
- Modify: `crates/pi-app-core/src/lib.rs`
- Modify: `crates/pi-app-core/src/error.rs`
- Modify: `crates/pi-app-core/src/prompt_run.rs`

- [ ] **Step 1: Add failing session control tests**

Add tests for:

- `list_session_tree` returns rows with labels and active path,
- `switch_session_leaf` changes active branch and rebuilds transcript source,
- `append_session_name` writes `session_info`,
- `start_new_session` creates a new runtime/session bundle,
- `compact_session_with_fake_summarizer` appends a `compaction` entry only after fake summary succeeds,
- failed fake summary leaves file unchanged.

Example:

```rust
#[test]
fn compact_session_with_fake_summarizer_appends_compaction_after_success() {
    let fixture = SessionControlFixture::from_tree_fixture();
    let before = std::fs::read_to_string(&fixture.path).unwrap();
    let summary = FakeSummarizer::new("summary from fake");

    let result = compact_session_with_summarizer(&fixture.config, &fixture.path, summary)
        .expect("compact")
        .expect("compaction result");

    assert_eq!(result.summary, "summary from fake");
    let after = std::fs::read_to_string(&fixture.path).unwrap();
    assert_ne!(before, after);
    assert!(after.contains(r#""type":"compaction""#));
}
```

- [ ] **Step 2: Run failing tests**

Run:

```bash
cargo test -p pi-app-core --test session_control
```

Expected: FAIL because core session control APIs do not exist.

- [ ] **Step 3: Implement control data types**

Add:

```rust
pub enum SessionTreeMode {
    Switch,
    Fork,
}

pub struct CoreSessionTreeRow {
    pub entry_id: String,
    pub parent_id: Option<String>,
    pub depth: usize,
    pub kind: String,
    pub label: Option<String>,
    pub timestamp: String,
    pub on_active_path: bool,
}

pub struct CoreCompactionResult {
    pub entry_id: String,
    pub summary: String,
    pub first_kept_entry_id: String,
    pub tokens_before: u64,
}
```

- [ ] **Step 4: Implement session control APIs**

Add:

```rust
pub fn load_session_tree(config: &CoreConfig, selector: &str) -> Result<Vec<CoreSessionTreeRow>, AppCoreError>
pub fn switch_session_leaf(config: &CoreConfig, selector: &str, entry_id: &str) -> Result<PreparedPromptRun, AppCoreError>
pub fn fork_session_from_entry(config: &CoreConfig, selector: &str, entry_id: &str) -> Result<PreparedPromptRun, AppCoreError>
pub fn append_session_name(config: &CoreConfig, selector: &str, name: &str) -> Result<(), AppCoreError>
```

If `PreparedPromptRun` construction needs prompt options, accept a `PromptRunOptions` parameter rather than duplicating runtime setup.

- [ ] **Step 5: Implement summarizer trait**

Add trait:

```rust
#[async_trait::async_trait]
pub trait CompactionSummarizer {
    async fn summarize(&self, request: CompactionSummaryRequest)
        -> Result<String, AppCoreError>;
}
```

Add fake test implementation in tests. Live provider summarizer can be implemented later in Task 8 when TUI wires actual runtime behavior.

- [ ] **Step 6: Implement append-after-success compaction**

Add:

```rust
pub async fn compact_session_with_summarizer<S>(
    config: &CoreConfig,
    selector: &str,
    settings: CompactionSettings,
    summarizer: &S,
) -> Result<Option<CoreCompactionResult>, AppCoreError>
where
    S: CompactionSummarizer + Sync;
```

Read the session, prepare compaction, call summarizer, then append `CompactionEntry`. If summarizer fails, do not append.

- [ ] **Step 7: Run core tests**

Run:

```bash
cargo test -p pi-app-core
```

Expected: PASS.

Reviewer check:

- Session control APIs are UI-agnostic.
- Failed compaction leaves session bytes unchanged.
- No live provider is used in default tests.

---

## Task 6: Add RPC Session Tree, Switch Leaf, And Compact Protocol

**Files:**

- Modify: `crates/pi-rpc/src/types.rs`
- Modify: `crates/pi-rpc/src/handler.rs`
- Modify: `crates/pi-rpc/tests/protocol.rs`
- Modify: `crates/pi-headless/src/rpc_loop.rs`
- Modify: `crates/pi-headless/tests/rpc_loop.rs`

- [ ] **Step 1: Add failing protocol roundtrip tests**

Add JSON roundtrip tests for:

- `{"type":"get_tree"}`
- `{"type":"switch_leaf","entryId":"u1"}`
- `{"type":"compact","instructions":"focus on files"}`

Expected response shapes:

- tree rows,
- success state,
- compaction result or typed error.

- [ ] **Step 2: Run failing protocol tests**

Run:

```bash
cargo test -p pi-rpc --test protocol
```

Expected: FAIL because protocol variants do not exist.

- [ ] **Step 3: Extend RPC types**

Add commands:

```rust
GetTree
SwitchLeaf { entry_id: String }
Compact { instructions: Option<String> }
```

Add outputs:

```rust
Tree { rows: Vec<RpcTreeRow> }
Compacted { entry_id: String, first_kept_entry_id: String, tokens_before: u64 }
```

Keep field names camelCase where the existing protocol uses camelCase.

- [ ] **Step 4: Add failing headless RPC loop tests**

Use mock/fake runtime path. Tests:

- `get_tree` returns rows for fixture session,
- `switch_leaf` changes state,
- `compact` with fake summarizer appends compaction,
- busy prompt rejects `switch_leaf` and `compact`.

- [ ] **Step 5: Run failing headless tests**

Run:

```bash
cargo test -p pi-headless --test rpc_loop
```

Expected: FAIL until handler is implemented.

- [ ] **Step 6: Implement handler routing**

Route RPC commands through `pi-app-core::session_control`. If the current runtime/session state cannot support compaction without broader refactor, implement a testable fake summarizer hook and return a typed "live compaction unavailable" for production until Task 8 completes. Do not call TypeScript.

- [ ] **Step 7: Run protocol and headless tests**

Run:

```bash
cargo test -p pi-rpc
cargo test -p pi-headless --test rpc_loop
```

Expected: PASS.

Reviewer check:

- Protocol remains deterministic and typed.
- Busy state prevents mutation.

---

## Task 7: Add TUI Slash Parser

**Files:**

- Create: `crates/pi-tui/src/slash.rs`
- Create: `crates/pi-tui/tests/slash.rs`
- Modify: `crates/pi-tui/src/lib.rs`
- Modify: `crates/pi-tui/src/error.rs`

- [ ] **Step 1: Write failing slash parser tests**

Add tests:

```rust
#[test]
fn parses_known_slash_commands() {
    assert_eq!(SlashCommand::parse("/tree").unwrap(), SlashCommand::Tree);
    assert_eq!(SlashCommand::parse("/resume").unwrap(), SlashCommand::Resume);
    assert_eq!(SlashCommand::parse("/fork").unwrap(), SlashCommand::Fork);
    assert_eq!(
        SlashCommand::parse("/name Planning Session").unwrap(),
        SlashCommand::Name { name: "Planning Session".to_owned() }
    );
    assert_eq!(
        SlashCommand::parse("/compact focus on files").unwrap(),
        SlashCommand::Compact { instructions: Some("focus on files".to_owned()) }
    );
}

#[test]
fn rejects_unknown_or_incomplete_slash_commands() {
    assert!(matches!(SlashCommand::parse("/wat"), Err(SlashError::UnknownCommand { .. })));
    assert!(matches!(SlashCommand::parse("/name"), Err(SlashError::MissingArgument { .. })));
}
```

- [ ] **Step 2: Run failing tests**

Run:

```bash
cargo test -p pi-tui --test slash
```

Expected: FAIL because parser does not exist.

- [ ] **Step 3: Implement parser**

Add enum:

```rust
pub enum SlashCommand {
    Compact { instructions: Option<String> },
    Tree,
    Fork,
    New,
    Name { name: String },
    Resume,
    Session,
    Help,
}
```

Only parse whole prompt text starting with `/`. Non-slash input should return `Ok(None)` from a helper:

```rust
pub fn parse_prompt_input(input: &str) -> Result<Option<SlashCommand>, SlashError>
```

- [ ] **Step 4: Wire module export**

Export `slash` from `crates/pi-tui/src/lib.rs`.

- [ ] **Step 5: Run tests**

Run:

```bash
cargo test -p pi-tui --test slash
```

Expected: PASS.

Reviewer check:

- Parser does not attempt autocomplete or editor behavior.
- Error messages do not clear input by themselves.

---

## Task 8: Add TUI Tree Selector And Session Control Commands

**Files:**

- Create: `crates/pi-tui/src/tree_view.rs`
- Modify: `crates/pi-tui/src/app.rs`
- Modify: `crates/pi-tui/src/event_loop.rs`
- Modify: `crates/pi-tui/src/view.rs`
- Modify: `crates/pi-tui/src/error.rs`
- Modify: `crates/pi-tui/tests/app.rs`
- Modify: `crates/pi-tui/tests/event_loop.rs`
- Modify: `crates/pi-tui/tests/view.rs`

- [ ] **Step 1: Add failing app state tests**

Tests:

- opening tree selector stores mode `Switch`,
- opening fork selector stores mode `Fork`,
- confirming tree selector returns `AppCommand::SwitchTreeEntry` or `AppCommand::ForkFromTreeEntry`,
- cancelling tree selector leaves prompt input unchanged.

- [ ] **Step 2: Run failing app tests**

Run:

```bash
cargo test -p pi-tui --test app tree
```

Expected: FAIL because tree state does not exist.

- [ ] **Step 3: Implement tree row model**

Add `TreeSelectorRow` with:

```rust
pub struct TreeSelectorRow {
    pub entry_id: String,
    pub label: String,
    pub detail: String,
    pub depth: usize,
    pub on_active_path: bool,
}
```

Keep rendering labels precomputed. Do not scan tree data during render.

- [ ] **Step 4: Implement app commands**

Extend `AppCommand` with:

```rust
OpenTree
OpenForkTree
SwitchTreeEntry { entry_id: String }
ForkFromTreeEntry { entry_id: String }
StartNewSession
NameSession { name: String }
OpenResumeSelector
```

Debug output must not include secrets. These commands do not carry secrets.

- [ ] **Step 5: Add failing event loop tests**

Tests:

- `/tree` opens tree selector and does not submit prompt,
- `/fork` opens fork selector,
- `/new` clears transcript and rebuilds runtime while idle,
- `/name demo` appends session info and keeps input behavior correct,
- `/resume` opens existing session selector through slash path,
- busy state rejects session control and leaves input/transcript/session unchanged.

- [ ] **Step 6: Run failing event loop tests**

Run:

```bash
cargo test -p pi-tui --test event_loop slash_tree
```

Expected: FAIL until routing is implemented.

- [ ] **Step 7: Wire slash routing**

In submit handling, before `SubmitPrompt`, call `slash::parse_prompt_input`. If it returns:

- `None`: submit normal prompt.
- `Some(command)`: dispatch command, clear input only after success.
- `Err(error)`: render typed error and keep input.

- [ ] **Step 8: Wire core session controls**

Use `pi-app-core::session_control` for tree loading, switch, fork, new, name, and resume. Runtime replacement must use existing idle-only replacement paths.

- [ ] **Step 9: Render tree selector**

In `view.rs`, render tree rows with stable indentation and active marker. Add narrow-width tests.

- [ ] **Step 10: Run TUI tests**

Run:

```bash
cargo test -p pi-tui --test app
cargo test -p pi-tui --test event_loop
cargo test -p pi-tui --test view
```

Expected: PASS.

Reviewer check:

- Slash success clears input; slash failure keeps input.
- Busy command attempts do not mutate durable state.
- Tree rendering does not do expensive per-row tree scans.

---

## Task 9: Add Non-Blocking TUI Manual Compaction

**Files:**

- Modify: `crates/pi-tui/src/runtime_task.rs`
- Modify: `crates/pi-tui/src/event_loop.rs`
- Modify: `crates/pi-tui/src/lib.rs`
- Modify: `crates/pi-tui/src/app.rs`
- Modify: `crates/pi-tui/tests/runtime_task.rs`
- Modify: `crates/pi-tui/tests/event_loop.rs`

- [ ] **Step 1: Add failing compaction task tests**

Tests:

- `/compact` returns before fake summarizer completes,
- prompt submission during compaction returns busy and does not clear input,
- abort during compaction cancels the task,
- successful compaction appends session entry and restores idle runtime,
- failed compaction leaves session and runtime intact.

- [ ] **Step 2: Run failing tests**

Run:

```bash
cargo test -p pi-tui --test event_loop compact
cargo test -p pi-tui --test runtime_task compact
```

Expected: FAIL until compaction task support exists.

- [ ] **Step 3: Extend task messages**

Either generalize `RuntimeTaskMessage` or add:

```rust
pub enum BackgroundTaskMessage {
    Runtime(RuntimeTaskMessage),
    CompactionFinished {
        result: Result<CoreCompactionResult, TuiError>,
        prepared: PreparedPromptRun,
    },
    CompactionCrashed { message: String },
}
```

Keep prompt runtime ownership rules clear. Do not store broad shared mutable runtime state.

- [ ] **Step 4: Add compaction status state**

In `TuiApp`, represent:

- idle,
- prompt running,
- compaction running,
- compaction failed,
- compaction completed.

Do not conflate compaction with prompt transcript streaming.

- [ ] **Step 5: Implement fake summarizer test hook**

Expose a test-only path so TUI tests can compact without OpenAI. Production summarizer should use Rust provider abstractions, not TypeScript.

- [ ] **Step 6: Implement live provider summarizer**

Use current model/provider selection and auth from `CoreConfig` to construct a provider request for the compaction summary. Reuse `pi-ai-provider` abstractions where possible. Do not duplicate OpenAI HTTP logic in TUI.

- [ ] **Step 7: Restore runtime after compaction**

After successful compaction append, reload config/session and rebuild `PreparedPromptRun`. If rebuild fails, surface typed error and keep the compaction entry because summary append already succeeded.

- [ ] **Step 8: Run compaction tests**

Run:

```bash
cargo test -p pi-tui --test runtime_task
cargo test -p pi-tui --test event_loop
```

Expected: PASS.

Reviewer check:

- `/compact` is non-blocking.
- Compaction failure does not partially append.
- Compaction success rebuilds runtime from compacted session.

---

## Task 10: Add Performance And Compatibility Coverage

**Files:**

- Modify: `crates/pi-session/tests/jsonl_store.rs`
- Modify: `crates/pi-app-core/tests/compaction.rs`
- Modify: `crates/pi-tui/tests/perf.rs`

- [ ] **Step 1: Add large tree test**

In `pi-session`, generate a 10,000-entry linear branch and a branchy tree. Assert tree build succeeds and active path is correct.

- [ ] **Step 2: Add compaction preparation performance test**

In `pi-app-core`, prepare compaction for a 10,000-entry active branch under a fixed budget. Mark as ignored if it is timing-sensitive.

- [ ] **Step 3: Add TUI tree selector performance test**

In `pi-tui/tests/perf.rs`, add ignored smoke:

```rust
#[test]
#[ignore = "performance smoke; run explicitly with --ignored --nocapture"]
fn tree_selector_render_1000_frames_under_budget() {
    // Build 10,000 tree rows.
    // Render selector 1,000 frames.
    // Assert elapsed under budget.
}
```

- [ ] **Step 4: Run perf smoke**

Run:

```bash
cargo test -p pi-tui --test perf -- --ignored --nocapture
```

Expected: PASS and existing budgets remain green.

Reviewer check:

- No recursive traversal remains in hot tree paths.
- Existing transcript performance budgets are preserved.

---

## Task 11: Final Cross-Crate Verification

**Files:**

- Check all changed files from prior tasks.

- [ ] **Step 1: Format check**

Run:

```bash
cargo fmt --all -- --check
```

Expected: PASS.

- [ ] **Step 2: Targeted crate tests**

Run:

```bash
cargo test -p pi-session
cargo test -p pi-app-config
cargo test -p pi-app-core
cargo test -p pi-rpc
cargo test -p pi-headless
cargo test -p pi-tui
```

Expected: PASS.

- [ ] **Step 3: Performance smoke**

Run:

```bash
cargo test -p pi-tui --test perf -- --ignored --nocapture
```

Expected: PASS.

- [ ] **Step 4: Workspace tests**

Run:

```bash
cargo test --workspace
```

Expected: PASS.

- [ ] **Step 5: Lints**

Run:

```bash
cargo clippy --workspace --all-targets -- -D warnings
```

Expected: PASS.

- [ ] **Step 6: Repository check**

Run:

```bash
npm run check
git diff --check
```

Expected: PASS.

- [ ] **Step 7: Secret and fallback audit**

Run:

```bash
rg -n "sk-|OPENAI_API_KEY=.*|packages/coding-agent|node|tsx|typescript|fallback|bridge" crates docs/superpowers --glob '!target/**'
```

Expected:

- no secret-looking strings in Rust production paths,
- TypeScript references only in docs/spec/plan or explicit reference comments,
- no production fallback/bridge code.

- [ ] **Step 8: Worktree audit**

Run:

```bash
git status --short
git diff --name-only
```

Expected:

- only intended Phase 5E files changed,
- no `packages/*` changes.

Reviewer check:

- Verification output is fresh from the final code state.
- The implementation satisfies every completion criterion in the spec.
