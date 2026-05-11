# Rust TUI Async Runtime Loop Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make the Rust TUI event loop responsive while prompts run by moving runtime prompt execution into spawned tasks and channel-delivered events.

**Architecture:** `pi-tui` keeps UI state in `TuiApp` and runtime ownership in a new runtime controller. On prompt submission, the controller moves `AgentRuntime` into a spawned task, stores the abort handle, and receives streamed `RuntimeEvent` plus completion through `tokio::sync::mpsc`. The terminal loop consumes runtime messages and non-blocking terminal input without awaiting provider work inline.

**Tech Stack:** Rust 2024, `tokio`, `mpsc`, existing `pi-agent-runtime`, `pi-ai-provider`, `pi-app-core`, `ratatui`, `crossterm`, `thiserror`.

---

## Source Mapping Rule

Read these files before implementation:

- `crates/pi-tui/src/event_loop.rs`
- `crates/pi-tui/src/lib.rs`
- `crates/pi-tui/src/app.rs`
- `crates/pi-tui/tests/event_loop.rs`
- `crates/pi-tui/tests/perf.rs`
- `crates/pi-app-core/src/prompt_run.rs`
- `crates/pi-agent-runtime/src/runtime.rs`
- `crates/pi-agent-runtime/src/abort.rs`
- `packages/coding-agent/src/modes/interactive/interactive-mode.ts`

TypeScript is reference material only. Do not call into TypeScript and do not add a fallback bridge.

## Scope Decisions

- Implement Phase 5B only: async runtime loop and responsive abort.
- Do not add model/session selectors.
- Do not add login UI.
- Do not add markdown or visual redesign.
- Do not expand provider support.
- Do not run `npm run check`.
- Do not commit unless the coordinator explicitly asks.

## Reviewer Gates

After each task, the implementer must provide:

- exact files changed,
- test command output,
- any deviations from this plan,
- any follow-up risk.

The reviewer should reject the task if:

- prompt execution is still awaited inline from the terminal key handler,
- runtime ownership is hidden behind broad shared mutable state,
- abort only works after prompt completion,
- tests require real providers, real API keys, or paid tokens,
- TypeScript runtime paths are introduced,
- direct hardcoded key checks are added outside key normalization/keymap code.

## File Structure

Create:

- `crates/pi-tui/src/runtime_task.rs`
- `crates/pi-tui/tests/runtime_task.rs`

Modify:

- `crates/pi-tui/src/lib.rs`
- `crates/pi-tui/src/event_loop.rs`
- `crates/pi-tui/src/app.rs`
- `crates/pi-tui/src/error.rs`
- `crates/pi-tui/tests/event_loop.rs`
- `crates/pi-tui/tests/perf.rs`

Do not modify:

- `packages/*`
- `crates/pi-headless/*` unless a regression forces a narrow routing fix
- `crates/pi-agent-runtime/*` unless the reviewer approves a small reusable hook

---

## Task 0: Audit Current Blocking Boundary

**Files:**

- Read: `crates/pi-tui/src/event_loop.rs`
- Read: `crates/pi-tui/src/lib.rs`
- Read: `crates/pi-tui/tests/event_loop.rs`
- Read: `crates/pi-agent-runtime/src/runtime.rs`
- Read: `crates/pi-agent-runtime/src/abort.rs`

- [ ] Confirm `TuiSession::submit_prompt()` currently awaits `prompt_with_event_sink()`.
- [ ] Confirm `handle_action()` currently awaits `session.submit_prompt(prompt)`.
- [ ] Confirm `RuntimeAbortHandle` is cloneable and can be called from outside the prompt task.
- [ ] Confirm `ProviderClient` and `Tool` are `Send`, so `AgentRuntime<Box<dyn ProviderClient>>` can be moved into a spawned task.
- [ ] Record findings in the implementation notes or task summary.

Reviewer check:

- The implementer identified the exact blocking path before editing.

---

## Task 1: Add Runtime Task Message And Controller Tests

**Files:**

- Create: `crates/pi-tui/tests/runtime_task.rs`
- Create: `crates/pi-tui/src/runtime_task.rs`
- Modify: `crates/pi-tui/src/lib.rs`

- [ ] Write failing tests in `crates/pi-tui/tests/runtime_task.rs`:

```rust
#[tokio::test]
async fn submit_prompt_returns_before_runtime_finishes() {
    // Build a TuiSession with a test runtime that waits before stopping.
    // Call submit_prompt with a runtime message sender.
    // Assert the submit call returns within 50 ms while completion has not arrived yet.
}

#[tokio::test]
async fn controller_rejects_concurrent_prompt() {
    // Start one pending prompt.
    // Submit a second prompt.
    // Assert the second submit returns a typed busy error.
}

#[tokio::test]
async fn completion_restores_runtime_for_second_prompt() {
    // Submit prompt one.
    // Drain messages through Finished.
    // Submit prompt two.
    // Assert prompt two is accepted and emits assistant text.
}
```

- [ ] Run:

```bash
cargo test -p pi-tui --test runtime_task
```

Expected: FAIL because `runtime_task` API does not exist.

- [ ] Implement `crates/pi-tui/src/runtime_task.rs` with:

```rust
pub enum RuntimeTaskMessage {
    Event(pi_ai_types::runtime::RuntimeEvent),
    Finished {
        runtime: pi_agent_runtime::AgentRuntime<Box<dyn pi_ai_provider::ProviderClient>>,
        result: Result<(), pi_agent_runtime::RuntimeError>,
    },
}

pub struct RuntimeController {
    runtime: Option<pi_agent_runtime::AgentRuntime<Box<dyn pi_ai_provider::ProviderClient>>>,
    active_abort: Option<pi_agent_runtime::RuntimeAbortHandle>,
}
```

- [ ] Add methods:

```rust
impl RuntimeController {
    pub fn new(runtime: pi_agent_runtime::AgentRuntime<Box<dyn pi_ai_provider::ProviderClient>>) -> Self;
    pub fn is_running(&self) -> bool;
    pub fn submit_prompt(
        &mut self,
        prompt: String,
        tx: tokio::sync::mpsc::UnboundedSender<RuntimeTaskMessage>,
    ) -> Result<(), TuiError>;
    pub fn abort(&self);
    pub fn finish(
        &mut self,
        runtime: pi_agent_runtime::AgentRuntime<Box<dyn pi_ai_provider::ProviderClient>>,
    );
}
```

- [ ] Add `TuiError::BusyPrompt` or equivalent typed error in `crates/pi-tui/src/error.rs`.
- [ ] Export `runtime_task` from `crates/pi-tui/src/lib.rs`.
- [ ] Re-run:

```bash
cargo test -p pi-tui --test runtime_task
```

Expected: PASS.

Reviewer check:

- Runtime is moved into the task, not shared through `Arc<Mutex<_>>`.
- Concurrent submit has a typed error.
- The task sends runtime back on completion.

---

## Task 2: Refactor TuiSession To Non-Blocking Submit

**Files:**

- Modify: `crates/pi-tui/src/event_loop.rs`
- Modify: `crates/pi-tui/tests/event_loop.rs`
- Test: `crates/pi-tui/tests/event_loop.rs`
- Test: `crates/pi-tui/tests/runtime_task.rs`

- [ ] Update failing tests in `crates/pi-tui/tests/event_loop.rs`:

```rust
#[tokio::test]
async fn tui_session_submit_does_not_await_runtime_completion() {
    // Start TuiSession with a pending runtime.
    // Call session.submit_prompt(prompt, tx).
    // Assert app state is Running immediately.
    // Assert no completion is required for submit to return.
}

#[tokio::test]
async fn tui_session_applies_runtime_messages_to_transcript() {
    // Send RuntimeTaskMessage::Event(AssistantText).
    // Assert transcript receives assistant text.
}

#[tokio::test]
async fn tui_session_runtime_failure_records_error_and_restores_runtime() {
    // Send RuntimeTaskMessage::Finished with Err(RuntimeError::Aborted or EventSink).
    // Assert state is recoverable and runtime can accept another prompt.
}
```

- [ ] Run:

```bash
cargo test -p pi-tui --test event_loop tui_session
```

Expected: FAIL because `TuiSession` still has async inline submit.

- [ ] Change `TuiSession` fields:

```rust
pub struct TuiSession {
    app: TuiApp,
    runtime: RuntimeController,
}
```

- [ ] Change `TuiSession::start()` to store `RuntimeController::new(prepared.runtime)`.
- [ ] Replace async `submit_prompt(&mut self, prompt: String)` with non-async:

```rust
pub fn submit_prompt(
    &mut self,
    prompt: String,
    tx: tokio::sync::mpsc::UnboundedSender<RuntimeTaskMessage>,
) -> Result<(), TuiError>
```

- [ ] Add:

```rust
pub fn handle_runtime_message(&mut self, message: RuntimeTaskMessage);
pub fn is_running(&self) -> bool;
```

- [ ] Ensure user transcript entry is added before spawning the runtime task.
- [ ] Ensure runtime event messages call `app.apply_runtime_event(event)`.
- [ ] Ensure finished messages call `runtime.finish(runtime)` and clear active prompt.
- [ ] Re-run:

```bash
cargo test -p pi-tui --test event_loop
cargo test -p pi-tui --test runtime_task
```

Expected: PASS.

Reviewer check:

- `TuiSession::submit_prompt()` is non-async.
- The returned runtime is always restored on task completion.
- Error handling does not lose the runtime.

---

## Task 3: Make Terminal Loop Channel-Driven

**Files:**

- Modify: `crates/pi-tui/src/lib.rs`
- Modify: `crates/pi-tui/tests/event_loop.rs`

- [ ] Add fake event-loop tests:

```rust
#[tokio::test]
async fn runtime_event_is_processed_while_terminal_loop_is_alive() {
    // Use a fake loop harness if needed.
    // Send RuntimeTaskMessage::Event while no key input is present.
    // Assert transcript updates without waiting for key input.
}

#[tokio::test]
async fn submit_action_does_not_block_following_quit_action() {
    // Submit a pending prompt.
    // Send Quit or Abort action.
    // Assert action is processed before runtime completion.
}
```

- [ ] Run:

```bash
cargo test -p pi-tui --test event_loop channel
```

Expected: FAIL until channel-driven loop exists.

- [ ] In `run_terminal_session()` create:

```rust
let (runtime_tx, mut runtime_rx) =
    tokio::sync::mpsc::unbounded_channel::<RuntimeTaskMessage>();
let mut tick = tokio::time::interval(Duration::from_millis(33));
```

- [ ] Replace inline prompt await in `handle_action()` with `session.submit_prompt(prompt, runtime_tx.clone())`.
- [ ] Use `tokio::select!`:

```rust
loop {
    tokio::select! {
        Some(message) = runtime_rx.recv() => {
            session.handle_runtime_message(message);
            dirty = true;
        }
        _ = tick.tick() => {
            while crossterm::event::poll(Duration::from_millis(0))? {
                let event = crossterm::event::read()?;
                // handle key/resize
                dirty = true;
            }
        }
    }

    if dirty {
        terminal.draw(|frame| view::render_app(frame, session.app()))?;
        dirty = false;
    }
}
```

- [ ] Ensure every loop iteration yields through `tokio::select!` or `tick`.
- [ ] Re-run:

```bash
cargo test -p pi-tui --test event_loop
```

Expected: PASS.

Reviewer check:

- No `await` of runtime prompt from key handling.
- No busy loop.
- Runtime messages are processed without terminal input.

---

## Task 4: Wire Responsive Abort And Pending Exit

**Files:**

- Modify: `crates/pi-tui/src/app.rs`
- Modify: `crates/pi-tui/src/event_loop.rs`
- Modify: `crates/pi-tui/src/lib.rs`
- Modify: `crates/pi-tui/tests/event_loop.rs`

- [ ] Add failing tests:

```rust
#[tokio::test]
async fn abort_while_prompt_running_calls_abort_handle_immediately() {
    // Start pending prompt.
    // Trigger abort action.
    // Assert app state is Aborting before runtime completion.
    // Assert runtime task later finishes with aborted/error result.
}

#[tokio::test]
async fn abort_does_not_poison_next_prompt() {
    // Submit prompt one and abort it.
    // Drain completion.
    // Submit prompt two.
    // Assert prompt two succeeds.
}

#[tokio::test]
async fn quit_while_running_aborts_then_exits_after_completion() {
    // Submit pending prompt.
    // Trigger quit.
    // Assert abort is called and pending exit is recorded.
    // Drain completion.
    // Assert loop exits.
}
```

- [ ] Run:

```bash
cargo test -p pi-tui --test event_loop abort
```

Expected: FAIL until abort path is fully responsive.

- [ ] Add pending-exit state to the loop/session if needed:

```rust
pending_exit_after_prompt: bool
```

- [ ] Ensure `AbortPrompt` action calls `RuntimeController::abort()` immediately.
- [ ] Ensure `Quit` while running calls abort and records pending exit.
- [ ] Ensure runtime completion clears running state and exits if pending exit is set.
- [ ] Re-run:

```bash
cargo test -p pi-tui --test event_loop
cargo test -p pi-tui --test runtime_task
```

Expected: PASS.

Reviewer check:

- Abort works while prompt task is still pending.
- A second prompt works after abort completion.
- Quit behavior is explicit and tested.

---

## Task 5: Update Performance Smoke

**Files:**

- Modify: `crates/pi-tui/tests/perf.rs`
- Modify: `docs/superpowers/reports/2026-05-11-rust-tui-foundation-verification.md` only if the coordinator wants cumulative reports.
- Optional Create: `docs/superpowers/reports/2026-05-11-rust-tui-async-runtime-loop-verification.md`

- [ ] Add ignored perf test:

```rust
#[test]
#[ignore = "performance smoke; run explicitly with --ignored --nocapture"]
fn event_loop_handles_10000_runtime_events_under_budget() {
    // Build TuiApp/EventLoop or TuiSession fake harness.
    // Apply 10,000 RuntimeTaskMessage::Event values.
    // Print elapsed_ms and avg_us.
    // Assert under documented budget.
}
```

- [ ] Add ignored perf test for runtime task overhead:

```rust
#[tokio::test]
#[ignore = "performance smoke; run explicitly with --ignored --nocapture"]
async fn mock_runtime_task_two_prompts_under_budget() {
    // Use mock openai-text through RuntimeController.
    // Submit and complete two prompts.
    // Print elapsed_ms.
}
```

- [ ] Run:

```bash
cargo test -p pi-tui --test perf -- --ignored --nocapture
```

Expected: PASS and prints measured values.

- [ ] Write a verification report with:
  - exact command,
  - pass/fail result,
  - event-loop runtime event count and timing,
  - render timing,
  - mock runtime task timing,
  - known follow-ups.

Reviewer check:

- Perf data is real command output, not estimated.
- Performance tests are ignored by default and run explicitly.

---

## Task 6: Regression Verification

**Files:** All Phase 5B files.

- [ ] Run:

```bash
cargo fmt --all -- --check
cargo test -p pi-tui
cargo test -p pi-cli --test smoke
cargo test -p pi-headless --test args
cargo test -p pi-headless --test runtime_factory
cargo test -p pi-headless --test session
cargo test -p pi-headless --test rpc_loop
cargo clippy --workspace --all-targets -- -D warnings
```

Expected: PASS.

- [ ] Run full workspace gate:

```bash
cargo test --workspace
```

Expected: PASS.

- [ ] Run:

```bash
git status --short
```

- [ ] Confirm only Phase 5B files plus expected docs are changed.
- [ ] Do not run `npm run check`.
- [ ] Do not commit unless the coordinator explicitly asks.

Reviewer check:

- All commands above have fresh output.
- No unrelated files are staged.
- No `git add -A` or `git add .` was used.

---

## Acceptance Checklist

- [ ] `TuiSession::submit_prompt()` is non-async and returns before runtime completion.
- [ ] Runtime prompt work runs in a spawned task.
- [ ] Runtime events reach transcript through a channel.
- [ ] Runtime completion returns runtime ownership to the session.
- [ ] Concurrent prompt submit is rejected or ignored by tested policy.
- [ ] Abort calls `RuntimeAbortHandle` while runtime task is pending.
- [ ] Prompt after abort still works.
- [ ] Terminal loop has no inline runtime prompt await.
- [ ] Terminal loop is not a busy loop.
- [ ] `pi --mock openai-text` still starts the Rust TUI.
- [ ] Headless prompt/control/RPC behavior remains stable.
- [ ] Perf smoke has data-backed output.
- [ ] No TypeScript runtime path was added.
