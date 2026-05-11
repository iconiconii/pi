# Rust Headless CLI/RPC Production Path Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Turn the Rust `pi-cli` smoke scaffold into the first Rust-native headless coding-agent production path with text, JSONL, and internal RPC modes.

**Architecture:** Add a reusable `pi-headless` library for headless orchestration and a focused `pi-app-config` library for app paths/settings/auth files. Keep `pi-cli` as a thin binary named `pi`; it parses args, maps exit codes, and delegates to `pi-headless`. Extend `pi-agent-runtime`, `pi-session`, `pi-tools`, and `pi-rpc` only where their stable boundaries are needed by the later Rust TUI.

**Tech Stack:** Rust 2024, Cargo workspace, `clap`, `tokio`, `serde`, `serde_json`, `thiserror`, `futures`, `async-trait`, `uuid`, `tempfile`, existing Phase 2 crates (`pi-ai-types`, `pi-ai-provider`, `pi-provider-openai`, `pi-provider-registry`, `pi-model-resolver`, `pi-agent-runtime`, `pi-session`, `pi-tools`, `pi-rpc`).

---

## Scope Decisions

- Binary name: expose the executable as `pi` in Phase 3; keep crate name `pi-cli`.
- Live model: require an explicit model from CLI/settings/env; do not add a hidden live default model.
- API key flag: do not support `--api-key`; use env or auth file only.
- RPC protocol: treat as internal v0 for Rust TUI and tests, not a documented public integration API.
- TypeScript: source remains reference-only; no TS compatibility wrapper and no fallback path.
- Provider scope: OpenAI live + local fake/mock only.
- Test scope: default tests must stay local and token-free.

## Execution Rules

- Do not run `npm run check`; this branch intentionally does not preserve TS production compatibility.
- Do not run real provider tests by default.
- Do not commit unless the user explicitly asks.
- When committing later, use explicit `git add <path>` only.
- Every code task follows TDD: write/adjust tests first, run the narrow failing test, implement, rerun the narrow test, then run the broader Rust gate when the slice is complete.
- Final verification for implementation:

```bash
cargo fmt --all -- --check
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

## File Structure

Create:

- `crates/pi-app-config/Cargo.toml`
- `crates/pi-app-config/src/lib.rs`
- `crates/pi-app-config/src/auth_file.rs`
- `crates/pi-app-config/src/error.rs`
- `crates/pi-app-config/src/paths.rs`
- `crates/pi-app-config/src/settings.rs`
- `crates/pi-app-config/tests/auth_file.rs`
- `crates/pi-app-config/tests/paths.rs`
- `crates/pi-app-config/tests/settings.rs`
- `crates/pi-headless/Cargo.toml`
- `crates/pi-headless/src/lib.rs`
- `crates/pi-headless/src/args.rs`
- `crates/pi-headless/src/context.rs`
- `crates/pi-headless/src/error.rs`
- `crates/pi-headless/src/io.rs`
- `crates/pi-headless/src/json_output.rs`
- `crates/pi-headless/src/prompt_input.rs`
- `crates/pi-headless/src/rpc_loop.rs`
- `crates/pi-headless/src/runtime_factory.rs`
- `crates/pi-headless/src/session.rs`
- `crates/pi-headless/src/system_prompt.rs`
- `crates/pi-headless/src/text_output.rs`
- `crates/pi-headless/src/tool_policy.rs`
- `crates/pi-headless/tests/args.rs`
- `crates/pi-headless/tests/context.rs`
- `crates/pi-headless/tests/json_output.rs`
- `crates/pi-headless/tests/prompt_input.rs`
- `crates/pi-headless/tests/runtime_factory.rs`
- `crates/pi-headless/tests/rpc_loop.rs`
- `crates/pi-headless/tests/session.rs`
- `crates/pi-headless/tests/system_prompt.rs`
- `crates/pi-headless/tests/text_output.rs`
- `crates/pi-headless/tests/tool_policy.rs`
- `crates/pi-cli/tests/live_smoke.rs`

Modify:

- `Cargo.toml`
- `crates/pi-ai-provider/src/stream.rs`
- `crates/pi-auth-config/src/env.rs`
- `crates/pi-auth-config/src/lib.rs`
- `crates/pi-auth-config/tests/env.rs`
- `crates/pi-agent-runtime/Cargo.toml`
- `crates/pi-agent-runtime/src/runtime.rs`
- `crates/pi-agent-runtime/src/error.rs`
- `crates/pi-agent-runtime/tests/runtime_events.rs`
- `crates/pi-agent-runtime/tests/tool_loop.rs`
- `crates/pi-cli/Cargo.toml`
- `crates/pi-cli/src/main.rs`
- `crates/pi-cli/tests/smoke.rs`
- `crates/pi-model-resolver/src/resolver.rs`
- `crates/pi-model-resolver/tests/resolver.rs`
- `crates/pi-provider-registry/src/registry.rs`
- `crates/pi-provider-registry/tests/registry.rs`
- `crates/pi-rpc/src/handler.rs`
- `crates/pi-rpc/src/lib.rs`
- `crates/pi-rpc/src/types.rs`
- `crates/pi-rpc/tests/protocol.rs`
- `crates/pi-session/src/error.rs`
- `crates/pi-session/src/lib.rs`
- `crates/pi-session/src/store.rs`
- `crates/pi-session/src/tree.rs`
- `crates/pi-session/tests/jsonl_store.rs`
- `crates/pi-tools/src/bash.rs`
- `crates/pi-tools/src/error.rs`
- `crates/pi-tools/src/fs_tools.rs`
- `crates/pi-tools/src/lib.rs`
- `crates/pi-tools/tests/bash.rs`
- `crates/pi-tools/tests/fs_tools.rs`

## Workspace Dependency Changes

Modify root `Cargo.toml`:

- Add members:
  - `crates/pi-app-config`
  - `crates/pi-headless`
- Add Tokio `signal` feature:

```toml
tokio = { version = "1", features = ["macros", "process", "rt", "rt-multi-thread", "signal", "sync", "time"] }
```

Do not add new crates unless an implementation task proves the existing workspace dependencies are insufficient.

---

### Task 1: Add Headless/App Config Crates And Thin `pi` Binary

**Files:**
- Modify: `Cargo.toml`
- Modify: `crates/pi-cli/Cargo.toml`
- Modify: `crates/pi-cli/src/main.rs`
- Create: `crates/pi-app-config/Cargo.toml`
- Create: `crates/pi-app-config/src/lib.rs`
- Create: `crates/pi-app-config/src/error.rs`
- Create: `crates/pi-headless/Cargo.toml`
- Create: `crates/pi-headless/src/lib.rs`
- Create: `crates/pi-headless/src/error.rs`
- Test: `crates/pi-cli/tests/smoke.rs`

- [ ] **Step 1: Write the failing binary-name smoke test**

Update `crates/pi-cli/tests/smoke.rs` so command helpers use `env!("CARGO_BIN_EXE_pi")` instead of `env!("CARGO_BIN_EXE_pi-cli")`. Add:

```rust
#[test]
fn pi_binary_prints_help_without_prompt() {
    let output = pi(["--help"]);

    assert!(output.status.success());
    assert!(stdout(&output).contains("Usage:"));
    assert_eq!(stderr(&output), "");
}
```

- [ ] **Step 2: Run the narrow failing test**

Run:

```bash
cargo test -p pi-cli --test smoke pi_binary_prints_help_without_prompt
```

Expected: FAIL because the binary is still named `pi-cli` or the new CLI shape is missing.

- [ ] **Step 3: Add workspace members and crate manifests**

Add `pi-app-config` and `pi-headless` to root `Cargo.toml`. Add minimal manifests:

```toml
[package]
name = "pi-headless"
version = "0.0.0"
edition.workspace = true
rust-version.workspace = true
license.workspace = true

[lints]
workspace = true

[dependencies]
clap.workspace = true
pi-agent-runtime = { path = "../pi-agent-runtime" }
pi-ai-provider = { path = "../pi-ai-provider" }
pi-ai-test-support = { path = "../pi-ai-test-support" }
pi-ai-types = { path = "../pi-ai-types" }
pi-app-config = { path = "../pi-app-config" }
pi-auth-config = { path = "../pi-auth-config" }
pi-model-resolver = { path = "../pi-model-resolver" }
pi-provider-openai = { path = "../pi-provider-openai" }
pi-provider-registry = { path = "../pi-provider-registry" }
pi-rpc = { path = "../pi-rpc" }
pi-session = { path = "../pi-session" }
pi-tools = { path = "../pi-tools" }
serde.workspace = true
serde_json.workspace = true
thiserror.workspace = true
tokio.workspace = true
uuid.workspace = true
```

Use a smaller dependency list for `pi-app-config`: `pi-auth-config`, `serde`, `serde_json`, `thiserror`, `url`, and `tempfile` only in dev-dependencies.

- [ ] **Step 4: Rename the binary target**

In `crates/pi-cli/Cargo.toml`, add:

```toml
[[bin]]
name = "pi"
path = "src/main.rs"
```

Update dependencies so `pi-cli` depends on `pi-headless` and no longer owns runtime/provider/session logic directly.

- [ ] **Step 5: Make `main.rs` thin**

Replace `crates/pi-cli/src/main.rs` with a thin entry:

```rust
#![forbid(unsafe_code)]

use std::process::ExitCode;

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    pi_headless::main(std::env::args_os()).await
}
```

- [ ] **Step 6: Add placeholder library roots**

`crates/pi-headless/src/lib.rs`:

```rust
#![forbid(unsafe_code)]
#![allow(clippy::module_name_repetitions)]

pub mod error;

use std::{ffi::OsString, process::ExitCode};

pub async fn main(_args: impl IntoIterator<Item = OsString>) -> ExitCode {
    ExitCode::SUCCESS
}
```

`crates/pi-app-config/src/lib.rs`:

```rust
#![forbid(unsafe_code)]
#![allow(clippy::module_name_repetitions)]

pub mod error;
```

- [ ] **Step 7: Verify metadata**

Run:

```bash
cargo metadata --no-deps --format-version 1
```

Expected: PASS and includes `pi-app-config`, `pi-headless`, and binary target `pi`.

- [ ] **Step 8: Commit checkpoint**

Skip unless the user explicitly asks for commits.

### Task 2: Implement App Paths, Settings, And Auth File Loading

**Files:**
- Create: `crates/pi-app-config/src/paths.rs`
- Create: `crates/pi-app-config/src/settings.rs`
- Create: `crates/pi-app-config/src/auth_file.rs`
- Modify: `crates/pi-app-config/src/lib.rs`
- Modify: `crates/pi-app-config/src/error.rs`
- Modify: `crates/pi-auth-config/src/env.rs`
- Modify: `crates/pi-auth-config/src/lib.rs`
- Test: `crates/pi-app-config/tests/paths.rs`
- Test: `crates/pi-app-config/tests/settings.rs`
- Test: `crates/pi-app-config/tests/auth_file.rs`
- Test: `crates/pi-auth-config/tests/env.rs`

- [ ] **Step 1: Write failing path tests**

Create `crates/pi-app-config/tests/paths.rs`:

```rust
use std::collections::BTreeMap;

use pi_app_config::{AgentPaths, PathEnv};

#[test]
fn agent_dir_defaults_to_home_pi_agent() {
    let env = PathEnv::from_map(BTreeMap::from([("HOME", "/tmp/home")]));

    let paths = AgentPaths::from_env(&env).unwrap();

    assert_eq!(paths.agent_dir(), std::path::Path::new("/tmp/home/.pi/agent"));
    assert_eq!(paths.auth_path(), std::path::Path::new("/tmp/home/.pi/agent/auth.json"));
    assert_eq!(paths.settings_path(), std::path::Path::new("/tmp/home/.pi/agent/settings.json"));
    assert_eq!(paths.sessions_dir(), std::path::Path::new("/tmp/home/.pi/agent/sessions"));
}

#[test]
fn env_overrides_agent_and_session_dirs() {
    let env = PathEnv::from_map(BTreeMap::from([
        ("HOME", "/tmp/home"),
        ("PI_CODING_AGENT_DIR", "/tmp/pi-agent"),
        ("PI_CODING_AGENT_SESSION_DIR", "/tmp/pi-sessions"),
    ]));

    let paths = AgentPaths::from_env(&env).unwrap();

    assert_eq!(paths.agent_dir(), std::path::Path::new("/tmp/pi-agent"));
    assert_eq!(paths.sessions_dir(), std::path::Path::new("/tmp/pi-sessions"));
}
```

- [ ] **Step 2: Write failing auth/settings tests**

Create tests for:

- missing auth file returns `None`, not an error
- malformed auth file returns typed error
- OpenAI API key loads from auth file shape:

```json
{
  "openai": {
    "type": "api_key",
    "key": "sk-file-secret",
    "baseUrl": "https://api.example.test/v1"
  }
}
```

- settings loads only Phase 3 fields:

```json
{
  "defaultProvider": "openai",
  "defaultModel": "gpt-5",
  "defaultThinkingLevel": "medium",
  "sessionDir": "/tmp/pi-sessions"
}
```

- auth errors and debug output never include `sk-file-secret`

- [ ] **Step 3: Run failing tests**

Run:

```bash
cargo test -p pi-app-config
cargo test -p pi-auth-config
```

Expected: FAIL because modules and auth merge APIs are missing.

- [ ] **Step 4: Implement path/config types**

Expose from `pi-app-config`:

```rust
pub use auth_file::{AuthFile, AuthFileCredential};
pub use paths::{AgentPaths, PathEnv};
pub use settings::{HeadlessSettings, SettingsFile};
```

`AgentPaths` must expand `~`, read `HOME`, `PI_CODING_AGENT_DIR`, and `PI_CODING_AGENT_SESSION_DIR`, and expose:

- `agent_dir()`
- `auth_path()`
- `settings_path()`
- `sessions_dir()`

- [ ] **Step 5: Implement auth file merge**

Add to `pi-auth-config`:

```rust
impl OpenAiAuth {
    pub fn from_sources(
        env: &impl EnvProvider,
        file: Option<OpenAiAuthFileEntry>,
    ) -> Result<Self, AuthConfigError> {
        // env OPENAI_API_KEY wins; file key is fallback.
        // env OPENAI_BASE_URL wins; file base_url is fallback.
    }
}
```

Use a small exported struct instead of making `pi-auth-config` depend on `pi-app-config`:

```rust
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenAiAuthFileEntry {
    pub api_key: SecretString,
    pub base_url: Option<url::Url>,
}
```

- [ ] **Step 6: Verify**

Run:

```bash
cargo test -p pi-app-config
cargo test -p pi-auth-config
```

Expected: PASS.

- [ ] **Step 7: Commit checkpoint**

Skip unless the user explicitly asks for commits.

### Task 3: Replace Smoke CLI Args With Headless Args

**Files:**
- Create: `crates/pi-headless/src/args.rs`
- Modify: `crates/pi-headless/src/lib.rs`
- Modify: `crates/pi-cli/tests/smoke.rs`
- Test: `crates/pi-headless/tests/args.rs`

- [ ] **Step 1: Write failing args tests**

Create `crates/pi-headless/tests/args.rs`:

```rust
use pi_headless::{Cli, Mode, ProviderArg};

#[test]
fn parses_text_mode_prompt() {
    let cli = Cli::parse_from(["pi", "--mode", "text", "--provider", "openai", "--model", "gpt-5", "hello"]);

    assert_eq!(cli.mode, Mode::Text);
    assert_eq!(cli.provider, Some(ProviderArg::OpenAi));
    assert_eq!(cli.model.as_deref(), Some("gpt-5"));
    assert_eq!(cli.messages, vec!["hello"]);
}

#[test]
fn print_is_text_mode_alias() {
    let cli = Cli::parse_from(["pi", "--print", "--provider", "openai", "--model", "gpt-5", "hello"]);

    assert_eq!(cli.effective_mode(), Mode::Text);
}

#[test]
fn api_key_flag_is_rejected() {
    let error = Cli::try_parse_from(["pi", "--api-key", "sk-secret", "hello"]).unwrap_err();

    assert!(error.to_string().contains("unexpected argument"));
}

#[test]
fn rpc_mode_does_not_require_prompt_text() {
    let cli = Cli::parse_from(["pi", "--mode", "rpc", "--provider", "openai", "--model", "gpt-5"]);

    assert_eq!(cli.mode, Mode::Rpc);
    assert!(cli.messages.is_empty());
}
```

- [ ] **Step 2: Run failing args tests**

Run:

```bash
cargo test -p pi-headless --test args
```

Expected: FAIL because `args.rs` does not exist.

- [ ] **Step 3: Implement `Cli` and mode parsing**

Use `clap::Parser` in `crates/pi-headless/src/args.rs`. Public API:

```rust
#[derive(Debug, Clone, Parser)]
#[command(name = "pi")]
pub struct Cli {
    #[arg(long, value_enum, default_value_t = Mode::Text)]
    pub mode: Mode,
    #[arg(long)]
    pub print: bool,
    #[arg(long, value_enum)]
    pub provider: Option<ProviderArg>,
    #[arg(long)]
    pub model: Option<String>,
    #[arg(long)]
    pub mock: Option<MockArg>,
    #[arg(long)]
    pub session: Option<String>,
    #[arg(long)]
    pub session_dir: Option<std::path::PathBuf>,
    #[arg(long)]
    pub r#continue: bool,
    #[arg(long)]
    pub fork: Option<String>,
    #[arg(long)]
    pub no_session: bool,
    #[arg(long)]
    pub system_prompt: Option<String>,
    #[arg(long = "append-system-prompt")]
    pub append_system_prompt: Vec<String>,
    #[arg(long)]
    pub no_context_files: bool,
    #[arg(long)]
    pub tools: Option<String>,
    #[arg(long)]
    pub no_tools: bool,
    #[arg(long)]
    pub no_builtin_tools: bool,
    #[arg(long)]
    pub cwd: Option<std::path::PathBuf>,
    #[arg(long)]
    pub stdin: bool,
    pub messages: Vec<String>,
}
```

Expose `effective_mode()` so `--print` maps to text mode.

- [ ] **Step 4: Add validation**

Add a `Cli::validate()` method that rejects:

- `--no-tools` with `--tools`
- `--no-session` with `--session`, `--continue`, or `--fork`
- `--mock` with `--provider`
- live provider without a model unless settings later supply one
- text/json mode with no prompt and no `--stdin`

- [ ] **Step 5: Verify**

Run:

```bash
cargo test -p pi-headless --test args
```

Expected: PASS.

- [ ] **Step 6: Commit checkpoint**

Skip unless the user explicitly asks for commits.

### Task 4: Prompt Input Loading From Args, Stdin, And `@file`

**Files:**
- Create: `crates/pi-headless/src/prompt_input.rs`
- Modify: `crates/pi-headless/src/lib.rs`
- Test: `crates/pi-headless/tests/prompt_input.rs`

- [ ] **Step 1: Write failing prompt input tests**

Create tests:

```rust
use pi_headless::prompt_input::{PromptInput, PromptInputOptions};

#[test]
fn joins_positional_messages_with_newlines() {
    let input = PromptInput::load(PromptInputOptions {
        cwd: temp_dir.path(),
        messages: &["hello".into(), "world".into()],
        stdin: None,
    }).unwrap();

    assert_eq!(input.text, "hello\nworld");
}

#[test]
fn loads_at_file_reference_as_utf8() {
    std::fs::write(temp_dir.path().join("note.txt"), "file text").unwrap();

    let input = PromptInput::load(PromptInputOptions {
        cwd: temp_dir.path(),
        messages: &["@note.txt".into()],
        stdin: None,
    }).unwrap();

    assert_eq!(input.text, "file text");
}

#[test]
fn combines_stdin_after_positional_text() {
    let input = PromptInput::load(PromptInputOptions {
        cwd: temp_dir.path(),
        messages: &["prefix".into()],
        stdin: Some("from stdin"),
    }).unwrap();

    assert_eq!(input.text, "prefix\nfrom stdin");
}
```

- [ ] **Step 2: Run failing test**

Run:

```bash
cargo test -p pi-headless --test prompt_input
```

Expected: FAIL.

- [ ] **Step 3: Implement prompt input loader**

Rules:

- A positional token beginning with `@` is a UTF-8 file path relative to `cwd`, unless it is exactly `@`.
- Non-`@file` tokens are literal prompt text.
- Multiple pieces are joined with `\n`.
- Missing file, directory path, or invalid UTF-8 returns typed `HeadlessError`.
- `stdin` text is appended after positional pieces.

- [ ] **Step 4: Verify**

Run:

```bash
cargo test -p pi-headless --test prompt_input
```

Expected: PASS.

- [ ] **Step 5: Commit checkpoint**

Skip unless the user explicitly asks for commits.

### Task 5: System Prompt And Context Discovery

**Files:**
- Create: `crates/pi-headless/src/context.rs`
- Create: `crates/pi-headless/src/system_prompt.rs`
- Modify: `crates/pi-headless/src/lib.rs`
- Test: `crates/pi-headless/tests/context.rs`
- Test: `crates/pi-headless/tests/system_prompt.rs`

- [ ] **Step 1: Write failing context tests**

Test discovery from `cwd` upward:

```rust
#[test]
fn discovers_agents_and_claude_files_from_cwd_upward() {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("AGENTS.md"), "root agents").unwrap();
    let project = root.path().join("project");
    std::fs::create_dir(&project).unwrap();
    std::fs::write(project.join("CLAUDE.md"), "project claude").unwrap();

    let files = load_context_files(&project, true).unwrap();

    assert_eq!(files.iter().map(|file| file.name.as_str()).collect::<Vec<_>>(), vec!["AGENTS.md", "CLAUDE.md"]);
}
```

Also test `include_context_files = false` returns empty.

- [ ] **Step 2: Write failing system prompt tests**

Test:

- default prompt contains current working directory
- default prompt lists selected tools
- custom prompt replaces default
- append prompt is appended
- context files are included under a project context section

- [ ] **Step 3: Run failing tests**

Run:

```bash
cargo test -p pi-headless --test context
cargo test -p pi-headless --test system_prompt
```

Expected: FAIL.

- [ ] **Step 4: Implement minimal prompt builder**

Keep it smaller than the TypeScript prompt. Required public types:

```rust
pub struct ContextFile {
    pub name: String,
    pub path: std::path::PathBuf,
    pub content: String,
}

pub struct SystemPromptOptions<'a> {
    pub cwd: &'a std::path::Path,
    pub selected_tools: &'a [&'a str],
    pub custom_prompt: Option<&'a str>,
    pub append: &'a [String],
    pub context_files: &'a [ContextFile],
}
```

Do not implement skills or prompt templates in Phase 3.

- [ ] **Step 5: Verify**

Run:

```bash
cargo test -p pi-headless --test context
cargo test -p pi-headless --test system_prompt
```

Expected: PASS.

- [ ] **Step 6: Commit checkpoint**

Skip unless the user explicitly asks for commits.

### Task 6: Session Lifecycle For Create/Open/Continue/Fork/No-Session

**Files:**
- Modify: `crates/pi-session/src/store.rs`
- Modify: `crates/pi-session/src/error.rs`
- Modify: `crates/pi-session/src/lib.rs`
- Create or modify: `crates/pi-headless/src/session.rs`
- Modify: `crates/pi-headless/src/lib.rs`
- Test: `crates/pi-session/tests/jsonl_store.rs`
- Test: `crates/pi-headless/tests/session.rs`

- [ ] **Step 1: Write failing `SessionStore` tests**

Add tests for:

- `SessionStore::path()` returns the backing path
- `SessionStore::last_entry_id()` returns the latest branch entry id
- `SessionStore::copy_to_new_session()` can fork entries into a new file with `parent_session`

- [ ] **Step 2: Write failing headless session tests**

Create `crates/pi-headless/tests/session.rs` covering:

- new session creates `<session-dir>/<uuid>.jsonl`
- `--continue` opens most recently modified session
- partial ID resolves a unique session
- ambiguous partial ID returns typed error
- `--fork` creates a new session with parent path
- `--no-session` creates an ephemeral temp-backed store and reports no stable path

- [ ] **Step 3: Run failing session tests**

Run:

```bash
cargo test -p pi-session --test jsonl_store
cargo test -p pi-headless --test session
```

Expected: FAIL.

- [ ] **Step 4: Implement reusable session APIs**

Add to `pi-session`:

```rust
impl SessionStore {
    pub fn path(&self) -> &std::path::Path;
    pub fn last_entry_id(&self) -> Option<&str>;
    pub fn fork_to(
        &self,
        path: impl AsRef<std::path::Path>,
        header: SessionHeader,
    ) -> Result<Self, SessionError>;
}
```

`fork_to` should copy active branch entries only unless tests show whole-file copy is needed for branch navigation. Prefer active branch for Phase 3 simplicity.

- [ ] **Step 5: Implement headless session selector**

In `pi-headless/src/session.rs`, expose:

```rust
pub enum SessionSelection {
    New,
    NoSession,
    ContinueLatest,
    Open(String),
    Fork(String),
}

pub struct HeadlessSession {
    pub store: SessionStore,
    pub path: Option<std::path::PathBuf>,
    pub is_ephemeral: bool,
}
```

Use `uuid::Uuid::new_v4()` for IDs unless later migration requires uuid v7.

- [ ] **Step 6: Verify**

Run:

```bash
cargo test -p pi-session --test jsonl_store
cargo test -p pi-headless --test session
```

Expected: PASS.

- [ ] **Step 7: Commit checkpoint**

Skip unless the user explicitly asks for commits.

### Task 7: Tool Policy And Built-In Tool Hardening

**Files:**
- Create: `crates/pi-headless/src/tool_policy.rs`
- Modify: `crates/pi-headless/src/lib.rs`
- Modify: `crates/pi-tools/src/lib.rs`
- Modify: `crates/pi-tools/src/bash.rs`
- Modify: `crates/pi-tools/src/fs_tools.rs`
- Modify: `crates/pi-tools/src/error.rs`
- Test: `crates/pi-headless/tests/tool_policy.rs`
- Test: `crates/pi-tools/tests/bash.rs`
- Test: `crates/pi-tools/tests/fs_tools.rs`

- [ ] **Step 1: Write failing tool policy tests**

Test:

- default policy enables all built-ins
- `--no-tools` returns empty set
- `--no-builtin-tools` returns empty set for Phase 3
- allowlist returns only requested names
- unknown allowlist name errors before provider call
- `--no-tools` plus allowlist errors

- [ ] **Step 2: Write failing tool hardening tests**

Add tests for:

- bash timeout returns typed timeout error
- bash output is truncated at configured byte cap
- fs tools reject paths outside cwd after canonicalization
- grep/find output ordering is deterministic

- [ ] **Step 3: Run failing tests**

Run:

```bash
cargo test -p pi-headless --test tool_policy
cargo test -p pi-tools
```

Expected: FAIL.

- [ ] **Step 4: Implement `ToolPolicy`**

Expose:

```rust
pub struct ToolPolicy {
    pub no_tools: bool,
    pub no_builtin_tools: bool,
    pub allowlist: Option<Vec<String>>,
}

impl ToolPolicy {
    pub fn build_tools(&self) -> Result<Vec<Box<dyn pi_tools::Tool>>, HeadlessError>;
}
```

- [ ] **Step 5: Harden tools**

Add:

- `BashTool::with_limits(timeout: Duration, max_output_bytes: usize)`
- default timeout and output cap
- path canonicalization helper that rejects escapes from cwd
- consistent typed errors in `ToolError`

Do not add interactive approvals in this phase.

- [ ] **Step 6: Verify**

Run:

```bash
cargo test -p pi-headless --test tool_policy
cargo test -p pi-tools
```

Expected: PASS.

- [ ] **Step 7: Commit checkpoint**

Skip unless the user explicitly asks for commits.

### Task 8: Add Incremental Runtime Event Sink

**Files:**
- Modify: `crates/pi-ai-provider/src/stream.rs`
- Modify: `crates/pi-agent-runtime/src/runtime.rs`
- Modify: `crates/pi-agent-runtime/src/error.rs`
- Test: `crates/pi-agent-runtime/tests/runtime_events.rs`
- Test: `crates/pi-agent-runtime/tests/tool_loop.rs`

- [ ] **Step 1: Write failing runtime event sink test**

Add a test proving event observation happens during prompt execution:

```rust
#[tokio::test]
async fn prompt_with_event_sink_observes_events_in_order() {
    let mut seen = Vec::new();
    let mut runtime = runtime_with_fake_provider(vec![
        FakeStep::Text("a".into()),
        FakeStep::Text("b".into()),
        FakeStep::Stop(StopReason::Stop),
    ]);

    let events = runtime
        .prompt_with_event_sink("hello", |event| {
            seen.push(event.clone());
            Ok(())
        })
        .await
        .unwrap();

    assert_eq!(seen, events);
}
```

- [ ] **Step 2: Add failing dynamic provider test**

Add a unit test that `Box<dyn ProviderClient>` can be used with `AgentRuntime`.

- [ ] **Step 3: Run failing tests**

Run:

```bash
cargo test -p pi-agent-runtime --test runtime_events
cargo test -p pi-agent-runtime --test tool_loop
```

Expected: FAIL.

- [ ] **Step 4: Implement boxed provider support**

In `crates/pi-ai-provider/src/stream.rs`, add:

```rust
#[async_trait]
impl<T> ProviderClient for Box<T>
where
    T: ProviderClient + ?Sized,
{
    async fn stream(&self, request: ProviderRequest) -> Result<ProviderEventStream, ProviderError> {
        (**self).stream(request).await
    }
}
```

- [ ] **Step 5: Implement event sink API**

Keep existing `prompt()` as a convenience wrapper:

```rust
pub async fn prompt(
    &mut self,
    text: impl Into<String> + Send,
) -> Result<Vec<RuntimeEvent>, RuntimeError> {
    self.prompt_with_event_sink(text, |_| Ok(())).await
}
```

Add:

```rust
pub async fn prompt_with_event_sink<F>(
    &mut self,
    text: impl Into<String> + Send,
    mut sink: F,
) -> Result<Vec<RuntimeEvent>, RuntimeError>
where
    F: FnMut(&RuntimeEvent) -> Result<(), RuntimeError> + Send;
```

Emit each `RuntimeEvent` to the sink as soon as it is produced, including tool results and stop events.

- [ ] **Step 6: Verify**

Run:

```bash
cargo test -p pi-agent-runtime
cargo test -p pi-ai-provider
```

Expected: PASS.

- [ ] **Step 7: Commit checkpoint**

Skip unless the user explicitly asks for commits.

### Task 9: Runtime Factory For Live And Mock Providers

**Files:**
- Create: `crates/pi-headless/src/runtime_factory.rs`
- Modify: `crates/pi-headless/src/lib.rs`
- Modify: `crates/pi-model-resolver/src/resolver.rs`
- Modify: `crates/pi-provider-registry/src/registry.rs`
- Test: `crates/pi-headless/tests/runtime_factory.rs`
- Test: `crates/pi-model-resolver/tests/resolver.rs`
- Test: `crates/pi-provider-registry/tests/registry.rs`

- [ ] **Step 1: Write failing runtime factory tests**

Cover:

- mock provider construction does not read `OPENAI_BASE_URL`
- live OpenAI construction requires explicit model
- settings model is used when CLI model is absent
- env auth wins over auth file
- auth file is used when env is absent
- unknown model returns typed error before provider call

- [ ] **Step 2: Run failing tests**

Run:

```bash
cargo test -p pi-headless --test runtime_factory
cargo test -p pi-model-resolver --test resolver
cargo test -p pi-provider-registry --test registry
```

Expected: FAIL.

- [ ] **Step 3: Implement provider selection**

Expose:

```rust
pub enum ProviderSelection {
    LiveOpenAi { model: String },
    MockOpenAiText,
}

pub struct RuntimeFactoryOptions {
    pub provider: ProviderSelection,
    pub session: pi_session::SessionStore,
    pub tools: Vec<Box<dyn pi_tools::Tool>>,
    pub thinking_level: pi_ai_types::model::ThinkingLevel,
}
```

Return `AgentRuntime<Box<dyn ProviderClient>>` so headless modes do not know provider concrete types.

- [ ] **Step 4: Enforce explicit live model**

`pi-model-resolver` can keep static metadata, but it must not provide a hidden live default. If settings provide `defaultModel`, treat that as explicit user config.

- [ ] **Step 5: Verify**

Run:

```bash
cargo test -p pi-headless --test runtime_factory
cargo test -p pi-model-resolver --test resolver
cargo test -p pi-provider-registry --test registry
```

Expected: PASS.

- [ ] **Step 6: Commit checkpoint**

Skip unless the user explicitly asks for commits.

### Task 10: Text And JSONL Output Envelopes

**Files:**
- Create: `crates/pi-headless/src/text_output.rs`
- Create: `crates/pi-headless/src/json_output.rs`
- Create: `crates/pi-headless/src/io.rs`
- Modify: `crates/pi-headless/src/lib.rs`
- Test: `crates/pi-headless/tests/text_output.rs`
- Test: `crates/pi-headless/tests/json_output.rs`

- [ ] **Step 1: Write failing text output tests**

Test:

- final assistant text is written to stdout only
- provider/runtime error writes only stderr and returns failure
- JSON-looking text is not escaped or wrapped in text mode

- [ ] **Step 2: Write failing JSON output tests**

Expected JSONL envelope examples:

```json
{"type":"session","id":"session-1","path":"/tmp/session.jsonl","ephemeral":false}
{"type":"event","event":{"type":"assistant_text","text":"hello"}}
{"type":"result","success":true,"sessionId":"session-1"}
```

Error envelope:

```json
{"type":"error","message":"missing required environment variable OPENAI_API_KEY","code":"missing_auth"}
```

- [ ] **Step 3: Run failing tests**

Run:

```bash
cargo test -p pi-headless --test text_output
cargo test -p pi-headless --test json_output
```

Expected: FAIL.

- [ ] **Step 4: Implement output writers**

Define a small writer abstraction for tests:

```rust
pub trait HeadlessWriter {
    fn stdout(&mut self, bytes: &[u8]) -> std::io::Result<()>;
    fn stderr(&mut self, bytes: &[u8]) -> std::io::Result<()>;
}
```

JSON mode must write one complete JSON value per line and must not put diagnostics on stdout unless wrapped as JSON.

- [ ] **Step 5: Verify**

Run:

```bash
cargo test -p pi-headless --test text_output
cargo test -p pi-headless --test json_output
```

Expected: PASS.

- [ ] **Step 6: Commit checkpoint**

Skip unless the user explicitly asks for commits.

### Task 11: Redesign Internal RPC Protocol V0

**Files:**
- Modify: `crates/pi-rpc/src/types.rs`
- Modify: `crates/pi-rpc/src/handler.rs`
- Modify: `crates/pi-rpc/src/lib.rs`
- Test: `crates/pi-rpc/tests/protocol.rs`

- [ ] **Step 1: Write failing protocol tests**

New command examples:

```json
{"type":"prompt","id":"1","message":"hello"}
{"type":"get_state","id":"2"}
{"type":"abort","id":"3"}
{"type":"shutdown","id":"4"}
```

New output examples:

```json
{"type":"ready","protocol":"pi-rpc-v0"}
{"type":"event","id":"1","event":{"type":"assistant_text","text":"hello"}}
{"type":"response","id":"1","success":true,"result":{"type":"prompt","sessionId":"session-1"}}
{"type":"response","id":"bad","success":false,"error":{"message":"unknown command","code":"unknown_command"}}
```

- [ ] **Step 2: Run failing protocol tests**

Run:

```bash
cargo test -p pi-rpc --test protocol
```

Expected: FAIL because the Phase 2 protocol lacks `shutdown`, `ready`, and event envelopes.

- [ ] **Step 3: Implement v0 types**

Expose:

```rust
pub enum RpcCommand {
    Prompt { id: Option<String>, message: String },
    GetState { id: Option<String> },
    Abort { id: Option<String> },
    Shutdown { id: Option<String> },
}

pub enum RpcOutput {
    Ready { protocol: String },
    Event { id: Option<String>, event: RuntimeEvent },
    Response(RpcResponse),
}
```

Keep request IDs optional but echo them when present.

- [ ] **Step 4: Update handler contract**

`RpcRuntime::prompt` should accept an event sink so RPC can emit incremental events before the final response:

```rust
async fn prompt<F>(&mut self, message: String, sink: F) -> Result<RpcPromptResult, RpcError>
where
    F: FnMut(RuntimeEvent) -> Result<(), RpcError> + Send;
```

If this is awkward with `async_trait`, use a boxed `RpcEventSink` trait.

- [ ] **Step 5: Verify**

Run:

```bash
cargo test -p pi-rpc --test protocol
```

Expected: PASS.

- [ ] **Step 6: Commit checkpoint**

Skip unless the user explicitly asks for commits.

### Task 12: Implement Headless RPC Loop

**Files:**
- Create: `crates/pi-headless/src/rpc_loop.rs`
- Modify: `crates/pi-headless/src/lib.rs`
- Test: `crates/pi-headless/tests/rpc_loop.rs`

- [ ] **Step 1: Write failing RPC loop tests**

Use in-memory input/output buffers. Cover:

- emits `ready` on start
- handles prompt and emits event before response
- handles `get_state`
- handles malformed JSON as structured error
- handles unknown command as structured error
- handles `abort`
- exits on `shutdown`
- keeps command-level errors inside RPC responses without killing the loop

- [ ] **Step 2: Run failing test**

Run:

```bash
cargo test -p pi-headless --test rpc_loop
```

Expected: FAIL.

- [ ] **Step 3: Implement loop**

Read stdin line by line with `tokio::io::AsyncBufReadExt`. Write outputs with one JSON value per line. Flush after each event/response.

Do not support concurrent prompts in this phase. If a prompt is active and another prompt arrives, return a typed `busy` response error.

- [ ] **Step 4: Verify**

Run:

```bash
cargo test -p pi-headless --test rpc_loop
```

Expected: PASS.

- [ ] **Step 5: Commit checkpoint**

Skip unless the user explicitly asks for commits.

### Task 13: Wire Text/JSON/RPC Modes In `pi-headless`

**Files:**
- Modify: `crates/pi-headless/src/lib.rs`
- Modify: `crates/pi-headless/src/args.rs`
- Modify: `crates/pi-headless/src/runtime_factory.rs`
- Modify: `crates/pi-headless/src/session.rs`
- Modify: `crates/pi-headless/src/text_output.rs`
- Modify: `crates/pi-headless/src/json_output.rs`
- Modify: `crates/pi-headless/src/rpc_loop.rs`
- Test: `crates/pi-cli/tests/smoke.rs`

- [ ] **Step 1: Replace old smoke tests with headless binary tests**

Update `crates/pi-cli/tests/smoke.rs` to cover:

- `pi --mock openai-text --print hello` prints `hello` to stdout
- `pi --mock openai-text --mode json hello` emits session/event/result envelopes
- `pi --mock openai-text --mode rpc` handles prompt/get_state/shutdown over stdin
- `pi --mock openai-text --model gpt-5 hello` fails because mock conflicts with model/live selection
- `pi --provider openai --model gpt-5 hello` with mock HTTP server redacts auth errors
- `pi hello` without provider/model/mock fails clearly
- mock mode ignores `OPENAI_BASE_URL` and proxy env

- [ ] **Step 2: Run failing smoke tests**

Run:

```bash
cargo test -p pi-cli --test smoke
```

Expected: FAIL.

- [ ] **Step 3: Implement `pi_headless::main`**

Flow:

1. Parse `Cli`.
2. Validate args.
3. Resolve `cwd`.
4. Load app paths/settings/auth file.
5. Resolve mode.
6. For text/json:
   - load prompt input
   - load context/system prompt
   - select session
   - select tools
   - construct runtime
   - run prompt with event sink
   - write output
7. For RPC:
   - construct long-lived runtime host
   - run RPC loop
8. Return `ExitCode::SUCCESS` or `ExitCode::FAILURE`.

- [ ] **Step 4: Implement signal handling**

Use `tokio::signal::ctrl_c()` where available. On Ctrl+C, call the runtime abort handle and exit non-zero if the prompt was aborted.

Keep signal handling small; deeper process lifecycle cleanup belongs to later TUI/production polish.

- [ ] **Step 5: Verify**

Run:

```bash
cargo test -p pi-cli --test smoke
```

Expected: PASS.

- [ ] **Step 6: Commit checkpoint**

Skip unless the user explicitly asks for commits.

### Task 14: Live Smoke Tests For OpenAI Headless Path

**Files:**
- Create or modify: `crates/pi-cli/tests/live_smoke.rs`
- Modify: `crates/pi-provider-openai/tests/live_smoke.rs` only if shared helper changes are needed

- [ ] **Step 1: Add ignored live tests**

Create ignored tests:

```rust
#[tokio::test]
#[ignore = "requires OPENAI_API_KEY and PI_OPENAI_SMOKE_MODEL"]
async fn live_openai_text_mode_smoke() {
    let model = std::env::var("PI_OPENAI_SMOKE_MODEL").expect("PI_OPENAI_SMOKE_MODEL required");
    let api_key = std::env::var("OPENAI_API_KEY").expect("OPENAI_API_KEY required");
    assert!(!model.trim().is_empty());
    assert!(!api_key.trim().is_empty());
    // spawn pi --provider openai --model <model> --print "Say pong."
}
```

Add a second ignored smoke for a tool-call prompt if the mock/tool flow is stable enough.

- [ ] **Step 2: Run default tests to prove ignored live tests do not run**

Run:

```bash
cargo test -p pi-cli --test live_smoke
```

Expected: PASS with tests ignored.

- [ ] **Step 3: Do not run live smoke by default**

Only run ignored tests if the user explicitly asks and provides credentials.

- [ ] **Step 4: Commit checkpoint**

Skip unless the user explicitly asks for commits.

### Task 15: Full Rust Gate And Plan Acceptance Review

**Files:**
- Modify only files needed by earlier tasks.
- No TypeScript edits required.

- [ ] **Step 1: Run formatting check**

Run:

```bash
cargo fmt --all -- --check
```

Expected: PASS. If it fails, run `cargo fmt --all`, review formatting-only diff, then rerun the check.

- [ ] **Step 2: Run workspace tests**

Run:

```bash
cargo test --workspace
```

Expected: PASS. Ignored live OpenAI tests must remain ignored unless explicitly requested.

- [ ] **Step 3: Run clippy**

Run:

```bash
cargo clippy --workspace --all-targets -- -D warnings
```

Expected: PASS.

- [ ] **Step 4: Manually verify CLI examples**

Run:

```bash
cargo run -p pi-cli --bin pi -- --mock openai-text --print "hello"
cargo run -p pi-cli --bin pi -- --mock openai-text --mode json "hello"
printf '{"type":"get_state","id":"state-1"}\n{"type":"shutdown","id":"shutdown-1"}\n' | cargo run -p pi-cli --bin pi -- --mock openai-text --mode rpc
```

Expected:

- text command prints only assistant text to stdout
- JSON command prints JSONL envelopes
- RPC command prints ready, state response, and shutdown response

- [ ] **Step 5: Check git status**

Run:

```bash
git status --short --branch
```

Expected: only Phase 3 Rust/docs files changed.

- [ ] **Step 6: Commit checkpoint**

Skip unless the user explicitly asks for commits. If asked, stage only explicit paths changed in this implementation phase.

## Implementation Handoff

Recommended execution mode: **Subagent-driven by task**, because the tasks are mostly independent after Task 1 and review checkpoints will catch protocol or boundary drift.

If executing inline, do the tasks in order. Do not start Task 13 until Tasks 2-12 pass their narrow tests.
