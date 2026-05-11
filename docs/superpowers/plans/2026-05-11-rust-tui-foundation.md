# Rust TUI Foundation Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build the first Rust-native interactive TUI path, backed by a reusable Rust app-core extracted from the headless prompt path.

**Architecture:** `pi-cli` stays thin and routes either to headless or TUI. `pi-app-core` owns shared config/session/runtime preparation without depending on clap or terminal rendering. `pi-tui` owns input, state, rendering, terminal lifecycle, and event-loop coordination over `pi-app-core`.

**Tech Stack:** Rust 2024, Cargo workspace, `tokio`, `clap`, `serde`, `thiserror`, `ratatui`, `crossterm`, existing Phase 4 Rust crates.

---

## Source Mapping Rule

Each task names the original TypeScript paths that define the behavior being migrated. Read those files before implementing the task, but do not call into TypeScript or preserve a TS runtime path.

## Scope Decisions

- Implement Phase 5A only: Rust TUI foundation.
- Use `ratatui` and `crossterm`; do not port the full TypeScript renderer.
- Extract shared runtime preparation into `pi-app-core` before wiring the TUI.
- Keep headless output formatting in `pi-headless`.
- Keep TUI rendering and terminal behavior in `pi-tui`.
- Do not add a TypeScript fallback, Node bridge, shell-out bridge, or compatibility wrapper.
- Do not run `npm run check`.
- Do not commit unless the user asks.

## Contract Clarifications

- `pi` with no prompt, no stdin, no control operation, default text mode, and no `--print` starts Rust TUI.
- `pi --interactive` starts the same Rust TUI path.
- `--interactive` conflicts with prompt text, `--stdin`, `--print`, `--mode json`, `--mode rpc`, and all control operations.
- `pi --mode text <prompt>`, `pi --print <prompt>`, `pi --mode json <prompt>`, `pi --mode rpc`, and Phase 4 control operations keep their existing behavior.
- Default tests must not require a real terminal, real provider API, real API key, or paid tokens.
- TUI tests should use fake runtime/terminal backends where possible.

## Intentional Differences From TypeScript

- Rust Phase 5A does not implement the full `packages/tui` component system.
- Rust Phase 5A does not implement TypeScript extension UI, login dialogs, image rendering, advanced selectors, external editor support, or full markdown rendering.
- Key handling must be action-based and configurable; no direct hardcoded key checks in app logic.
- Terminal lifecycle uses Rust RAII guards instead of the TypeScript `ProcessTerminal` lifecycle.

---

## Phase 5A File Structure

Create:

- `crates/pi-app-core/Cargo.toml`
- `crates/pi-app-core/src/lib.rs`
- `crates/pi-app-core/src/error.rs`
- `crates/pi-app-core/src/options.rs`
- `crates/pi-app-core/src/config.rs`
- `crates/pi-app-core/src/prompt_run.rs`
- `crates/pi-app-core/src/events.rs`
- `crates/pi-app-core/tests/config.rs`
- `crates/pi-app-core/tests/prompt_run.rs`
- `crates/pi-tui/Cargo.toml`
- `crates/pi-tui/src/lib.rs`
- `crates/pi-tui/src/error.rs`
- `crates/pi-tui/src/app.rs`
- `crates/pi-tui/src/input.rs`
- `crates/pi-tui/src/keymap.rs`
- `crates/pi-tui/src/transcript.rs`
- `crates/pi-tui/src/view.rs`
- `crates/pi-tui/src/terminal.rs`
- `crates/pi-tui/src/event_loop.rs`
- `crates/pi-tui/tests/input.rs`
- `crates/pi-tui/tests/keymap.rs`
- `crates/pi-tui/tests/app.rs`
- `crates/pi-tui/tests/view.rs`
- `crates/pi-tui/tests/event_loop.rs`

Modify:

- `Cargo.toml`
- `Cargo.lock`
- `crates/pi-cli/Cargo.toml`
- `crates/pi-cli/src/main.rs`
- `crates/pi-cli/tests/smoke.rs`
- `crates/pi-headless/Cargo.toml`
- `crates/pi-headless/src/args.rs`
- `crates/pi-headless/src/lib.rs`
- `crates/pi-headless/src/context.rs`
- `crates/pi-headless/src/runtime_factory.rs`
- `crates/pi-headless/src/session.rs`
- `crates/pi-headless/src/system_prompt.rs`
- `crates/pi-headless/src/tool_policy.rs`
- `crates/pi-headless/tests/args.rs`

---

## Task 0: Verify Source Behavior And Current Rust Boundary

**Source TypeScript:**

- `packages/coding-agent/src/modes/interactive/interactive-mode.ts`
- `packages/coding-agent/src/modes/interactive/components/footer.ts`
- `packages/coding-agent/src/modes/interactive/components/assistant-message.ts`
- `packages/coding-agent/src/modes/interactive/components/tool-execution.ts`
- `packages/tui/src/tui.ts`
- `packages/tui/src/terminal.ts`
- `packages/tui/src/keybindings.ts`
- `packages/tui/src/keys.ts`
- `packages/tui/src/components/input.ts`

**Rust targets:** Documentation note only.

- [ ] Read the TypeScript files above enough to confirm product intent:
  - input area plus transcript,
  - footer/status,
  - action-based keybindings,
  - terminal lifecycle restore,
  - prompt streaming and abort.
- [ ] Read current Rust entry points:
  - `crates/pi-cli/src/main.rs`
  - `crates/pi-headless/src/args.rs`
  - `crates/pi-headless/src/lib.rs`
  - `crates/pi-headless/src/runtime_factory.rs`
  - `crates/pi-headless/src/session.rs`
  - `crates/pi-headless/src/system_prompt.rs`
  - `crates/pi-headless/src/tool_policy.rs`
- [ ] Confirm no TypeScript runtime path will be introduced.
- [ ] Confirm this phase is Phase 5A only and does not implement advanced selectors or login UI.

## Task 1: Add Workspace Crates And Dependencies

**Source TypeScript:**

- `packages/tui/package.json`
- `packages/tui/src/tui.ts`
- `packages/tui/src/terminal.ts`

**Files:**

- Modify: `Cargo.toml`
- Modify: `Cargo.lock`
- Create: `crates/pi-app-core/Cargo.toml`
- Create: `crates/pi-app-core/src/lib.rs`
- Create: `crates/pi-app-core/src/error.rs`
- Create: `crates/pi-tui/Cargo.toml`
- Create: `crates/pi-tui/src/lib.rs`
- Create: `crates/pi-tui/src/error.rs`

- [ ] Add workspace dependencies:

```toml
ratatui = "0.29"
crossterm = "0.29"
unicode-width = "0.2"
```

- [ ] Add `crates/pi-app-core` and `crates/pi-tui` to workspace members.
- [ ] Create `pi-app-core` with dependencies on existing Rust app crates:

```toml
[dependencies]
pi-agent-runtime = { path = "../pi-agent-runtime" }
pi-ai-provider = { path = "../pi-ai-provider" }
pi-ai-types = { path = "../pi-ai-types" }
pi-app-config = { path = "../pi-app-config" }
pi-auth-config = { path = "../pi-auth-config" }
pi-model-resolver = { path = "../pi-model-resolver" }
pi-provider-registry = { path = "../pi-provider-registry" }
pi-session = { path = "../pi-session" }
pi-tools = { path = "../pi-tools" }
thiserror.workspace = true
tokio.workspace = true
```

- [ ] Create `pi-tui` with dependencies:

```toml
[dependencies]
pi-app-core = { path = "../pi-app-core" }
pi-ai-types = { path = "../pi-ai-types" }
ratatui.workspace = true
crossterm.workspace = true
thiserror.workspace = true
tokio.workspace = true
unicode-width.workspace = true
```

- [ ] Add minimal `lib.rs` modules and error types.
- [ ] Run:

```bash
cargo test -p pi-app-core
cargo test -p pi-tui
```

Expected: PASS with empty crate tests.

## Task 2: Extract Core Options And Config Loading

**Source TypeScript:**

- `packages/coding-agent/src/config.ts`
- `packages/coding-agent/src/core/settings-manager.ts`
- `packages/coding-agent/src/core/auth-storage.ts`

**Files:**

- Create: `crates/pi-app-core/src/options.rs`
- Create: `crates/pi-app-core/src/config.rs`
- Create: `crates/pi-app-core/tests/config.rs`
- Modify: `crates/pi-app-core/src/lib.rs`
- Modify: `crates/pi-headless/src/lib.rs`

- [ ] Add failing tests in `crates/pi-app-core/tests/config.rs`:
  - loads cwd from explicit option,
  - loads agent paths from env,
  - exposes settings/auth/session dir,
  - missing settings file uses defaults.
- [ ] Run:

```bash
cargo test -p pi-app-core --test config
```

Expected: FAIL because config API does not exist.

- [ ] Implement typed options independent from clap:

```rust
pub struct CoreConfigOptions<'env> {
    pub cwd: Option<std::path::PathBuf>,
    pub path_env: &'env dyn pi_app_config::PathEnvironment,
}

pub struct CoreConfig {
    pub cwd: std::path::PathBuf,
    pub paths: pi_app_config::AgentPaths,
    pub settings: pi_app_config::HeadlessSettings,
    pub auth_file: pi_app_config::AuthFile,
    pub session_dir: std::path::PathBuf,
}
```

- [ ] Move or mirror `resolve_cwd` and `RunConfig::load` logic from `pi-headless/src/lib.rs` into `pi-app-core`.
- [ ] Keep `pi-headless` using `CoreConfig::load` through a wrapper so headless behavior is unchanged.
- [ ] Re-run:

```bash
cargo test -p pi-app-core --test config
cargo test -p pi-headless --test runtime_factory
cargo test -p pi-cli --test smoke config_check
```

Expected: PASS.

## Task 3: Extract Runtime Preparation Into App Core

**Source TypeScript:**

- `packages/coding-agent/src/modes/interactive/interactive-mode.ts`
- `packages/coding-agent/src/core/model-resolver.ts`
- `packages/coding-agent/src/core/session-manager.ts`

**Files:**

- Create: `crates/pi-app-core/src/prompt_run.rs`
- Create: `crates/pi-app-core/src/events.rs`
- Create: `crates/pi-app-core/tests/prompt_run.rs`
- Modify: `crates/pi-app-core/src/lib.rs`
- Modify: `crates/pi-headless/Cargo.toml`
- Modify: `crates/pi-headless/src/lib.rs`
- Modify: `crates/pi-headless/src/runtime_factory.rs`
- Modify: `crates/pi-headless/src/session.rs`
- Modify: `crates/pi-headless/src/system_prompt.rs`
- Modify: `crates/pi-headless/src/tool_policy.rs`

- [ ] Add failing tests in `crates/pi-app-core/tests/prompt_run.rs`:
  - mock provider selection builds without reading OpenAI auth,
  - live provider still requires explicit model/auth as before,
  - tool policy returns expected built-in tool names,
  - no-session creates an ephemeral session,
  - selected tool names reach system prompt construction.
- [ ] Run:

```bash
cargo test -p pi-app-core --test prompt_run
```

Expected: FAIL because prompt-run API does not exist.

- [ ] Move reusable types from `pi-headless` to `pi-app-core`:
  - `ProviderSelection`
  - `RuntimeFactory`
  - `RuntimeFactoryOptions`
  - `select_provider`
  - `select_provider_from_env`
  - `ToolPolicy`
  - `HeadlessSession` renamed or aliased as `CoreSession`
  - `SessionSelection`
  - `select_session`
  - `build_system_prompt`
  - `SystemPromptOptions`
- [ ] Add `PromptRunOptions` independent from clap:

```rust
pub struct PromptRunOptions {
    pub provider: Option<CoreProviderArg>,
    pub mock: Option<CoreMockArg>,
    pub model: Option<String>,
    pub session_selection: SessionSelection,
    pub no_context_files: bool,
    pub no_tools: bool,
    pub no_builtin_tools: bool,
    pub tool_allowlist: Option<Vec<String>>,
    pub system_prompt: Option<String>,
    pub append_system_prompt: Vec<String>,
}
```

- [ ] Add `PreparedPromptRun`:

```rust
pub struct PreparedPromptRun {
    pub runtime: pi_agent_runtime::AgentRuntime<Box<dyn pi_ai_provider::ProviderClient>>,
    pub session_path: Option<std::path::PathBuf>,
    pub ephemeral: bool,
    pub tool_names: Vec<String>,
    pub system_prompt: String,
}
```

- [ ] Keep `pi-headless` API exports for tests by re-exporting moved types if needed.
- [ ] Re-run:

```bash
cargo test -p pi-app-core --test prompt_run
cargo test -p pi-headless --test runtime_factory
cargo test -p pi-headless --test session
cargo test -p pi-headless --test tool_policy
cargo test -p pi-headless --test system_prompt
cargo test -p pi-cli --test smoke
```

Expected: PASS.

## Task 4: Add Interactive CLI Argument Routing

**Source TypeScript:**

- `packages/coding-agent/src/cli/args.ts`
- `packages/coding-agent/src/modes/interactive/interactive-mode.ts`

**Files:**

- Modify: `crates/pi-headless/src/args.rs`
- Modify: `crates/pi-headless/tests/args.rs`
- Modify: `crates/pi-cli/src/main.rs`
- Modify: `crates/pi-cli/Cargo.toml`
- Modify: `crates/pi-cli/tests/smoke.rs`

- [ ] Add failing `pi-headless` args tests:

```rust
#[test]
fn no_prompt_default_text_mode_enters_interactive() {
    let cli = Cli::parse_from(["pi"]);
    assert_eq!(cli.entry_mode(), EntryMode::Interactive);
    assert_eq!(cli.validate(), Ok(()));
}

#[test]
fn explicit_interactive_enters_interactive() {
    let cli = Cli::parse_from(["pi", "--interactive"]);
    assert_eq!(cli.entry_mode(), EntryMode::Interactive);
}

#[test]
fn interactive_rejects_prompt_text() {
    let cli = Cli::parse_from(["pi", "--interactive", "hello"]);
    assert_eq!(cli.validate().unwrap_err(), ValidationError::InteractivePromptConflict);
}

#[test]
fn interactive_rejects_json_mode() {
    let cli = Cli::parse_from(["pi", "--interactive", "--mode", "json"]);
    assert_eq!(cli.validate().unwrap_err(), ValidationError::InteractiveModeConflict);
}
```

- [ ] Run:

```bash
cargo test -p pi-headless --test args interactive
```

Expected: FAIL because `--interactive` and `EntryMode` do not exist.

- [ ] Add `pub interactive: bool` to `Cli`.
- [ ] Add `EntryMode::{Headless, Interactive}`.
- [ ] Update validation so missing prompt is allowed only when entry mode is interactive.
- [ ] Add explicit conflicts for `--interactive`.
- [ ] Modify `pi-cli` to parse args once and route:
  - interactive -> `pi_tui::main(cli-derived options).await`
  - otherwise -> existing `pi_headless::main(args).await`
- [ ] Add `pi-tui` dependency to `pi-cli`.
- [ ] Add smoke tests using a test hook environment variable such as `PI_TUI_TEST_EXIT=1` so no real terminal is required:

```rust
#[test]
fn no_args_routes_to_interactive_test_hook() {
    let output = isolated_command()
        .env("PI_TUI_TEST_EXIT", "1")
        .output()
        .expect("pi should run");
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert!(stderr(&output).contains("Rust TUI test startup"));
}
```

- [ ] Re-run:

```bash
cargo test -p pi-headless --test args interactive
cargo test -p pi-cli --test smoke interactive
```

Expected: PASS.

## Task 5: Build TUI Input Buffer

**Source TypeScript:**

- `packages/tui/src/components/input.ts`
- `packages/tui/src/keys.ts`
- `packages/tui/src/undo-stack.ts`

**Files:**

- Create: `crates/pi-tui/src/input.rs`
- Create: `crates/pi-tui/tests/input.rs`
- Modify: `crates/pi-tui/src/lib.rs`

- [ ] Add failing tests:
  - insert plain text at cursor,
  - delete backward,
  - move left/right,
  - move start/end,
  - clear input,
  - support newline insertion.
- [ ] Run:

```bash
cargo test -p pi-tui --test input
```

Expected: FAIL.

- [ ] Implement:

```rust
pub struct InputBuffer {
    text: String,
    cursor: usize,
}
```

- [ ] Cursor movement must be UTF-8 safe. Use char boundaries rather than raw byte decrement.
- [ ] Return immutable accessors for text/cursor.
- [ ] Re-run:

```bash
cargo test -p pi-tui --test input
```

Expected: PASS.

## Task 6: Build Configurable Keymap

**Source TypeScript:**

- `packages/tui/src/keybindings.ts`
- `packages/tui/src/keys.ts`
- `packages/coding-agent/src/core/keybindings.ts`

**Files:**

- Create: `crates/pi-tui/src/keymap.rs`
- Create: `crates/pi-tui/tests/keymap.rs`
- Modify: `crates/pi-tui/src/lib.rs`

- [ ] Add failing tests:
  - default key resolves `submitPrompt`,
  - default key resolves `abortPrompt`,
  - default key resolves `quit`,
  - user binding can override an action,
  - unknown key returns no action,
  - duplicate user binding reports conflict.
- [ ] Run:

```bash
cargo test -p pi-tui --test keymap
```

Expected: FAIL.

- [ ] Implement action enum:

```rust
pub enum TuiAction {
    SubmitPrompt,
    InsertNewline,
    AbortPrompt,
    Quit,
    ClearInput,
    DeleteBackward,
    MoveCursorLeft,
    MoveCursorRight,
    MoveCursorStart,
    MoveCursorEnd,
}
```

- [ ] Implement `Keymap` that maps normalized key ids to actions.
- [ ] Keep app logic action-based. Do not use direct hardcoded key checks in `app.rs` or `event_loop.rs`.
- [ ] Re-run:

```bash
cargo test -p pi-tui --test keymap
```

Expected: PASS.

## Task 7: Build Transcript And TUI State Machine

**Source TypeScript:**

- `packages/coding-agent/src/modes/interactive/interactive-mode.ts`
- `packages/coding-agent/src/modes/interactive/components/assistant-message.ts`
- `packages/coding-agent/src/modes/interactive/components/tool-execution.ts`

**Files:**

- Create: `crates/pi-tui/src/transcript.rs`
- Create: `crates/pi-tui/src/app.rs`
- Create: `crates/pi-tui/tests/app.rs`
- Modify: `crates/pi-tui/src/lib.rs`

- [ ] Add failing tests:
  - starts idle with empty input,
  - submit action moves input into transcript as user message and enters running,
  - assistant text runtime events append/update assistant transcript entry,
  - tool call and tool result events add transcript entries,
  - stop/completed returns to idle,
  - runtime error records error and returns to idle,
  - abort action transitions running -> aborting.
- [ ] Run:

```bash
cargo test -p pi-tui --test app
```

Expected: FAIL.

- [ ] Implement:

```rust
pub enum PromptState {
    Idle,
    Running,
    Aborting,
    Error,
    Exiting,
}

pub enum TranscriptEntry {
    User { text: String },
    Assistant { text: String },
    Thinking { text: String },
    ToolCall { id: String, name: String },
    ToolResult { id: String, text: String },
    Error { message: String },
}
```

- [ ] Add `TuiApp` state and pure reducer-style methods:
  - `apply_action`
  - `begin_prompt`
  - `apply_runtime_event`
  - `complete_prompt`
  - `fail_prompt`
- [ ] Re-run:

```bash
cargo test -p pi-tui --test app
```

Expected: PASS.

## Task 8: Build Pure Rendering Layer

**Source TypeScript:**

- `packages/tui/src/tui.ts`
- `packages/tui/src/components/text.ts`
- `packages/tui/src/components/box.ts`
- `packages/coding-agent/src/modes/interactive/components/footer.ts`

**Files:**

- Create: `crates/pi-tui/src/view.rs`
- Create: `crates/pi-tui/src/theme.rs`
- Create: `crates/pi-tui/tests/view.rs`
- Modify: `crates/pi-tui/src/lib.rs`

- [ ] Add failing rendering tests with ratatui `TestBackend`:
  - idle app renders transcript/input/footer,
  - running app renders status as running,
  - error app renders error status,
  - narrow width does not panic,
  - footer includes provider/model and key hints.
- [ ] Run:

```bash
cargo test -p pi-tui --test view
```

Expected: FAIL.

- [ ] Implement `render_app(frame, app)` using `ratatui`.
- [ ] Use simple paragraphs/blocks only; no full markdown renderer.
- [ ] Ensure text wrapping/clamping handles narrow widths.
- [ ] Re-run:

```bash
cargo test -p pi-tui --test view
```

Expected: PASS.

## Task 9: Add Terminal Lifecycle Abstraction

**Source TypeScript:**

- `packages/tui/src/terminal.ts`
- `packages/tui/src/tui.ts`

**Files:**

- Create: `crates/pi-tui/src/terminal.rs`
- Create: `crates/pi-tui/tests/event_loop.rs`
- Modify: `crates/pi-tui/src/lib.rs`

- [ ] Add failing fake-backend tests:
  - terminal guard enters raw/alternate state on start,
  - guard restores state on drop,
  - explicit error path still restores state,
  - test mode can run without real terminal.
- [ ] Run:

```bash
cargo test -p pi-tui --test event_loop terminal
```

Expected: FAIL.

- [ ] Implement `TerminalGuard` around crossterm setup/teardown.
- [ ] Implement fake terminal lifecycle recorder for tests.
- [ ] Keep terminal code isolated from app state.
- [ ] Re-run:

```bash
cargo test -p pi-tui --test event_loop terminal
```

Expected: PASS.

## Task 10: Wire TUI Event Loop With Fake Runtime

**Source TypeScript:**

- `packages/coding-agent/src/modes/interactive/interactive-mode.ts`
- `packages/coding-agent/src/modes/interactive/components/tool-execution.ts`

**Files:**

- Create: `crates/pi-tui/src/event_loop.rs`
- Modify: `crates/pi-tui/src/lib.rs`
- Modify: `crates/pi-tui/tests/event_loop.rs`

- [ ] Add failing tests:
  - submit prompt sends prompt to fake runtime,
  - fake assistant text reaches transcript,
  - fake stop returns app to idle,
  - abort action calls fake runtime abort handle,
  - quit exits event loop cleanly.
- [ ] Run:

```bash
cargo test -p pi-tui --test event_loop
```

Expected: FAIL.

- [ ] Define a TUI runtime driver trait in `pi-tui` or `pi-app-core`:

```rust
pub trait TuiRuntimeDriver {
    fn submit_prompt(&mut self, prompt: String) -> RuntimeHandle;
    fn abort(&mut self);
}
```

The exact signature may use async trait or channels if that fits the implementation better. Keep tests fakeable.

- [ ] Implement event-loop reducer that consumes UI input events and runtime events.
- [ ] Do not require a real terminal in tests.
- [ ] Re-run:

```bash
cargo test -p pi-tui --test event_loop
```

Expected: PASS.

## Task 11: Wire TUI To Real App Core Runtime

**Source TypeScript:**

- `packages/coding-agent/src/modes/interactive/interactive-mode.ts`

**Files:**

- Modify: `crates/pi-tui/src/lib.rs`
- Modify: `crates/pi-tui/src/event_loop.rs`
- Modify: `crates/pi-tui/src/app.rs`
- Modify: `crates/pi-app-core/src/prompt_run.rs`
- Create or modify: `crates/pi-tui/tests/event_loop.rs`

- [ ] Add integration-style fake-provider test:
  - construct TUI startup options with `mock = openai-text`,
  - submit prompt through the TUI driver,
  - assert assistant text reaches transcript,
  - assert session remains usable for a second prompt.
- [ ] Run:

```bash
cargo test -p pi-tui --test event_loop real_runtime
```

Expected: FAIL.

- [ ] Implement `pi_tui::run(options) -> Result<(), TuiError>`.
- [ ] Convert CLI-derived options into `pi-app-core` config and prompt-run options.
- [ ] Run prompt work through `AgentRuntime::prompt_with_event_sink`.
- [ ] Send runtime events back into the TUI event loop.
- [ ] Use runtime abort handle for abort action.
- [ ] Re-run:

```bash
cargo test -p pi-tui --test event_loop
cargo test -p pi-app-core --test prompt_run
```

Expected: PASS.

## Task 12: Preserve Headless Behavior Through Refactor

**Source TypeScript:**

- None; this is Rust regression protection.

**Files:**

- Modify: `crates/pi-headless/src/lib.rs`
- Modify: `crates/pi-headless/tests/args.rs`
- Modify: `crates/pi-cli/tests/smoke.rs`

- [ ] Run focused regression suite:

```bash
cargo test -p pi-headless --test args
cargo test -p pi-headless --test runtime_factory
cargo test -p pi-headless --test session
cargo test -p pi-headless --test rpc_loop
cargo test -p pi-cli --test smoke
```

Expected: PASS.

- [ ] If any regression fails, fix only the extracted boundary or CLI routing needed to restore previous behavior.
- [ ] Confirm:
  - prompt text path still works,
  - JSON prompt path still works,
  - RPC path still works,
  - control operations still bypass prompt loading,
  - `--print` stays text-mode prompt output.

## Task 13: Add Manual TUI Smoke Guidance Without Automated Real-Terminal Requirement

**Source TypeScript:**

- `AGENTS.md` tmux testing guidance.
- `packages/coding-agent/src/modes/interactive/interactive-mode.ts`

**Files:**

- Modify: `docs/superpowers/specs/2026-05-11-rust-tui-foundation-design.md`
- Modify: `docs/superpowers/plans/2026-05-11-rust-tui-foundation.md`
- Optional Modify: `crates/pi-tui/README.md` if created.

- [x] Document a manual tmux smoke command for Rust TUI, but do not make default tests depend on tmux.
- [x] Include:

```bash
tmux new-session -d -s pi-rust-tui-test -x 100 -y 30
tmux send-keys -t pi-rust-tui-test "cd /home/icon/.config/superpowers/worktrees/pi/rust-ai-substrate-reset && PI_CODING_AGENT_DIR=$(mktemp -d) cargo run -p pi-cli -- --mock openai-text" Enter
sleep 3 && tmux capture-pane -t pi-rust-tui-test -p
tmux kill-session -t pi-rust-tui-test
```

- [x] Note that automated verification remains cargo-only.

## Task 14: Final Workspace Verification

**Files:** All Phase 5A files.

- [ ] Run:

```bash
cargo fmt --all -- --check
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

Expected: PASS.

- [ ] Run:

```bash
git status --short
```

- [ ] Confirm only intended Phase 5A files are modified.
- [ ] Do not run `npm run check`.
- [ ] Do not commit unless the user asks.

## Functional Review Checklist

- [ ] No TypeScript runtime path was added.
- [ ] `pi` no-args routes to Rust TUI.
- [ ] `pi --interactive` routes to Rust TUI.
- [ ] `--interactive` conflicts are validated.
- [ ] Existing headless prompt/control/RPC behavior remains stable.
- [ ] TUI state machine can submit, stream, complete, fail, abort, and exit.
- [ ] TUI rendering handles narrow widths without panic.
- [ ] TUI terminal guard restores terminal state in success and error paths.
- [ ] TUI runtime integration works with mock provider only.
- [ ] Secrets remain redacted in errors and transcript.

## Performance Review Checklist

- [ ] TUI rendering is pure and bounded by transcript length plus terminal viewport.
- [ ] Prompt runtime work does not block terminal input handling.
- [ ] Runtime events are passed by channel; shared mutable state is minimized.
- [ ] Terminal redraws are event-driven or tick-limited, not busy-looped.
- [ ] App-core extraction does not duplicate expensive config/session loading per render.
- [ ] Large transcript behavior is documented for a later scrollback/windowing phase if not optimized in Phase 5A.
