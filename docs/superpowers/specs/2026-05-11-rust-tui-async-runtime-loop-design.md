# Rust TUI Async Runtime Loop Refactor Spec

Status: Draft for implementation handoff
Date: 2026-05-11
Phase: 5B

## Decision

Phase 5B makes the Rust TUI responsive while prompts are running. Phase 5A proved that `pi-cli -> pi-tui -> pi-app-core -> AgentRuntime` can run through the mock provider, but prompt execution is still awaited inline by the terminal loop. This blocks input handling during long prompts and makes abort behavior structurally weak.

The next refactor should move prompt execution into a runtime task and communicate with the TUI through channels. The TUI event loop should own UI state and terminal rendering; the runtime task should own prompt execution and stream runtime events back to the UI. TypeScript remains reference material only.

## Planner And Reviewer Role

This document is intended for another implementer. The coordinator for this phase should act as planner and reviewer, not as the implementation worker.

Reviewer responsibilities:

- Check that every implementation task stays inside the Phase 5B boundary.
- Review diffs for architecture drift before the next task starts.
- Require red/green tests for behavior changes.
- Require cargo verification evidence before accepting a task.
- Reject TypeScript fallback, Node bridge, shell-out bridge, or compatibility paths.
- Reject direct key checks in app logic; key handling must remain action-based.

## Current State

Phase 5A created:

- `crates/pi-app-core`: shared config/session/runtime preparation.
- `crates/pi-tui`: minimal input buffer, keymap, app state, transcript, rendering, terminal guard, event-loop reducer, and mock runtime integration.
- `pi-cli` routing for no-args and `--interactive`.
- Cargo-only validation and perf smoke.

Current issue:

- `crates/pi-tui/src/event_loop.rs::TuiSession::submit_prompt()` awaits `AgentRuntime::prompt_with_event_sink()` inline.
- `crates/pi-tui/src/lib.rs::handle_action()` awaits `session.submit_prompt(prompt)`.
- While a prompt runs, the terminal loop cannot process key input, resize, redraw, or abort immediately.

## Goals

- Keep the Rust TUI responsive while a prompt is running.
- Submit prompt work through a spawned async runtime task.
- Stream `RuntimeEvent` values back into TUI state through a channel.
- Make abort immediate from the UI by storing and calling `RuntimeAbortHandle`.
- Prevent concurrent prompts while one prompt is active.
- Restore idle/error state after prompt success, abort, or failure.
- Preserve Phase 5A visible behavior and headless regression behavior.
- Add functional and performance tests that prove the event loop is channel-driven and not blocked by runtime work.

## Non-Goals

- No model selector.
- No session selector.
- No login/auth UI.
- No full markdown renderer.
- No extension UI.
- No provider matrix expansion.
- No TypeScript runtime path.
- No real provider calls in default tests.
- No large visual redesign.
- No scrollback/windowing optimization beyond documenting the follow-up.

## Architecture

### Runtime Ownership

`AgentRuntime<Box<dyn ProviderClient>>` should not be shared behind locks for prompt execution. Instead:

1. `TuiSession` owns a `RuntimeController`.
2. When idle, `RuntimeController` holds `Some(AgentRuntime<...>)`.
3. On submit, the controller takes the runtime, clones its `RuntimeAbortHandle`, marks itself running, and spawns a prompt task that owns the runtime.
4. The task sends streamed runtime events to the UI channel.
5. When the prompt finishes, the task sends the runtime back in a completion message.
6. `RuntimeController` stores the returned runtime and clears the active abort handle.

This preserves session continuity without lock contention and keeps the UI event loop responsive.

### Message Types

Add a focused runtime task message type rather than forcing runtime ownership into the pure reducer event enum:

```rust
pub enum RuntimeTaskMessage {
    Event(pi_ai_types::runtime::RuntimeEvent),
    Finished {
        runtime: pi_agent_runtime::AgentRuntime<Box<dyn pi_ai_provider::ProviderClient>>,
        result: Result<(), pi_agent_runtime::RuntimeError>,
    },
}
```

The existing pure `TuiEvent` may stay useful for unit tests, but the real terminal loop should receive runtime messages through `tokio::sync::mpsc`.

### Runtime Controller

Create `crates/pi-tui/src/runtime_task.rs`.

Primary responsibilities:

- Own idle runtime.
- Spawn prompt tasks.
- Store active abort handle.
- Reject concurrent prompt submission.
- Abort active prompt.
- Accept returned runtime after task completion.

Expected public surface:

```rust
pub struct RuntimeController {
    runtime: Option<pi_agent_runtime::AgentRuntime<Box<dyn pi_ai_provider::ProviderClient>>>,
    active_abort: Option<pi_agent_runtime::RuntimeAbortHandle>,
}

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

The exact signature may change if implementation pressure requires it, but ownership must stay explicit and testable.

### TUI Session

`TuiSession` should become a thin application/session coordinator:

- owns `TuiApp`,
- owns `RuntimeController`,
- exposes `submit_prompt(prompt, tx)` as a non-async operation,
- exposes `handle_runtime_message(message)` to update app state and restore runtime ownership,
- exposes `abort()` to call runtime abort and update app state.

`TuiSession::submit_prompt()` must not await provider/runtime work.

### Terminal Event Loop

`crates/pi-tui/src/lib.rs::run_terminal_session()` should use a channel-driven loop:

- create `mpsc::unbounded_channel::<RuntimeTaskMessage>()`,
- draw initial frame,
- loop with `tokio::select!` over runtime messages and a terminal tick,
- on terminal tick, drain available crossterm events with non-blocking `event::poll(Duration::from_millis(0))`,
- handle key actions,
- redraw when state changes or at a bounded tick rate.

The implementation can keep the current `crossterm` blocking API as long as each terminal poll is non-blocking and the async loop yields through `tokio::time`.

### State Transitions

Submit:

- Idle/Error + non-empty input -> user message added, input cleared, state Running, runtime task spawned.
- Running/Aborting -> ignored or explicit busy state; no second runtime task.

Runtime event:

- Assistant text/thinking/tool event -> transcript update.
- Stop -> state Idle, unless task later reports failure.

Runtime finish success:

- runtime ownership restored.
- active abort cleared.
- state Idle if not already Idle.

Runtime finish error:

- runtime ownership restored.
- active abort cleared.
- error transcript entry added.
- state Error, except abort can use a clear aborted message and return to Idle if that is the chosen UX.

Abort:

- Running -> call active abort handle, state Aborting.
- Idle/Error -> no-op.

Quit:

- Idle/Error -> exit.
- Running/Aborting -> either abort first then exit after completion, or reject quit until settled. Phase 5B should choose one behavior and test it. Recommended: `Ctrl+D` while running calls abort and sets a pending exit flag.

## Error Handling

- Runtime task send failure should convert to `RuntimeError::EventSink { message }`.
- Runtime failure should be displayed in transcript and status without panicking.
- Abort should not poison the runtime for the next prompt.
- Channel closure should end the TUI loop cleanly after terminal restoration.
- Secrets must remain redacted through existing provider/runtime errors.

## Testing Strategy

Default tests must remain cargo-only and token-free.

Required tests:

- Runtime controller rejects concurrent submit.
- Runtime controller submit returns before runtime completion.
- Runtime event messages update transcript while prompt remains active.
- Abort action calls `RuntimeAbortHandle` while prompt task is running.
- Runtime completion restores the runtime so a second prompt can run.
- Runtime error records transcript error and returns to recoverable state.
- Terminal loop processes a fake UI action while a fake runtime task is pending.
- Existing headless tests still pass.

Performance tests:

- Event-loop processing of 10,000 runtime events stays under a documented budget.
- Render perf smoke remains under the Phase 5A budget.
- Runtime task startup/completion overhead is measured with mock provider.

## Acceptance Criteria

- `TuiSession::submit_prompt()` no longer awaits runtime prompt completion.
- A prompt can be in flight while UI events continue to be processed.
- Abort can be issued while runtime work is in flight.
- The same runtime/session can handle a second prompt after success or abort.
- Existing Phase 5A visible behavior remains.
- `cargo fmt --all -- --check`, `cargo test --workspace`, and `cargo clippy --workspace --all-targets -- -D warnings` pass.
- Perf smoke records event-loop and render/runtime numbers.

## Later Phases

- Phase 5C: transcript scrolling/windowing and richer render ergonomics.
- Phase 5D: model/session selectors.
- Phase 5E: auth/login UI.
- Phase 6: broader Rust provider matrix from `packages/ai`.
