# Rust TUI Foundation Refactor Spec

Status: Draft for user review
Date: 2026-05-11

## Decision

Phase 5A starts the Rust rewrite of the interactive experience. It creates a Rust-native TUI foundation that can run a real prompt loop without TypeScript, while keeping the first slice small enough to verify.

The phase does not attempt to port all of `packages/tui` or the full `packages/coding-agent/src/modes/interactive/interactive-mode.ts` surface. It establishes the reusable application core and the minimal interactive shell needed for future TUI work.

TypeScript remains reference material only. Do not add a TypeScript fallback, Node wrapper, N-API bridge, shell-out bridge, or degraded TS production path.

## Goals

- Add a Rust TUI production path for the default interactive agent experience.
- Extract shared prompt/session/runtime preparation out of `pi-headless` into a reusable Rust app-core crate.
- Keep `pi-cli` thin and route no-prompt interactive startup to Rust.
- Build a minimal terminal UI that can:
  - accept prompt input,
  - submit a prompt to the Rust runtime,
  - stream assistant/tool/runtime events into the transcript,
  - show session, model, provider, tool, and busy/idle state,
  - abort an active prompt,
  - exit cleanly and restore terminal state.
- Preserve existing headless text, JSON, RPC, and control-operation behavior.
- Keep tests local, deterministic, and token-free.

## Non-Goals

- No full `packages/tui` rewrite.
- No full parity with TypeScript `interactive-mode.ts`.
- No TypeScript runtime path.
- No extension/plugin UI.
- No OAuth/login dialogs.
- No settings editor.
- No model/session/tree/scoped-model advanced selectors.
- No image rendering.
- No full markdown renderer.
- No external editor integration.
- No custom prompt-resource UI.
- No web UI work.
- No provider matrix expansion beyond existing Rust provider support.
- No real provider calls in default tests.
- No requirement that `npm run check` passes on this branch.

## Product Boundary

Phase 5A should produce a usable but intentionally small interactive loop:

1. User runs `pi` without prompt text or control flags.
2. Rust starts the TUI.
3. TUI shows an input area and status/footer.
4. User types a prompt and submits it.
5. Runtime streams events into the transcript.
6. User can submit another prompt in the same session.
7. User can abort an active prompt or exit.

This is the first Rust interactive path, not the final interactive product. Missing TypeScript features should fail by being absent, not by silently falling back to TS.

## Mode Selection

`pi-cli` should keep explicit headless modes stable:

- `pi --mode text <prompt>` remains one-shot text output.
- `pi --mode json <prompt>` remains JSONL prompt output.
- `pi --mode rpc` remains JSONL RPC over stdin/stdout.
- Control operations from Phase 4 remain control operations and never enter TUI.

Interactive mode starts when:

- no prompt text is provided,
- `--stdin` is not set,
- no Phase 4 control operation is set,
- `--mode` is the default text mode,
- `--print` is not set.

Add `--interactive` as an explicit alias for the same Rust TUI startup path. `--interactive` conflicts with prompt text, `--stdin`, `--print`, `--mode json`, `--mode rpc`, and control operations.

Do not introduce `--no-interactive` in this phase.

## Original TypeScript Reference Paths

Interactive agent:

- `packages/coding-agent/src/modes/interactive/interactive-mode.ts`
- `packages/coding-agent/src/modes/interactive/components/footer.ts`
- `packages/coding-agent/src/modes/interactive/components/assistant-message.ts`
- `packages/coding-agent/src/modes/interactive/components/tool-execution.ts`
- `packages/coding-agent/src/modes/interactive/components/model-selector.ts`
- `packages/coding-agent/src/modes/interactive/components/session-selector.ts`
- `packages/coding-agent/src/modes/interactive/theme/theme.ts`

TUI library:

- `packages/tui/src/tui.ts`
- `packages/tui/src/terminal.ts`
- `packages/tui/src/keybindings.ts`
- `packages/tui/src/keys.ts`
- `packages/tui/src/components/input.ts`
- `packages/tui/src/components/text.ts`
- `packages/tui/src/components/box.ts`
- `packages/tui/src/components/markdown.ts`
- `packages/tui/src/components/select-list.ts`

These paths define product intent and useful behavior, not runtime compatibility.

## Rust Target Shape

Create:

- `crates/pi-app-core`
- `crates/pi-tui`

Modify:

- `Cargo.toml`
- `Cargo.lock`
- `crates/pi-cli/Cargo.toml`
- `crates/pi-cli/src/main.rs`
- `crates/pi-cli/tests/smoke.rs`
- `crates/pi-headless/Cargo.toml`
- `crates/pi-headless/src/args.rs`
- `crates/pi-headless/src/lib.rs`
- `crates/pi-headless/src/runtime_factory.rs`
- `crates/pi-headless/src/session.rs`
- `crates/pi-headless/src/system_prompt.rs`
- `crates/pi-headless/src/tool_policy.rs`
- existing Rust runtime/session/config crates only as needed.

Suggested `pi-app-core` modules:

- `args_bridge.rs`: typed options shared by headless and TUI without depending on clap.
- `config.rs`: cwd, settings, auth-file, session-dir loading.
- `prompt_run.rs`: runtime/session/tool/system-prompt preparation.
- `events.rs`: app-level event types derived from `RuntimeEvent`.
- `error.rs`: shared app-core errors.

Suggested `pi-tui` modules:

- `lib.rs`: public TUI entry point.
- `app.rs`: state machine for transcript, input, prompt lifecycle, and status.
- `event_loop.rs`: terminal/input/runtime event coordination.
- `terminal.rs`: terminal backend trait and crossterm implementation.
- `view.rs`: pure rendering functions.
- `input.rs`: editable prompt buffer.
- `keymap.rs`: configurable keybinding registry.
- `theme.rs`: minimal styling tokens.
- `transcript.rs`: transcript model.
- `error.rs`: TUI errors.

## Dependency Direction

Allowed:

- `pi-cli -> pi-headless`
- `pi-cli -> pi-tui`
- `pi-headless -> pi-app-core`
- `pi-tui -> pi-app-core`
- `pi-app-core -> pi-agent-runtime`
- `pi-app-core -> pi-session`
- `pi-app-core -> pi-tools`
- `pi-app-core -> pi-app-config`
- `pi-app-core -> pi-auth-config`
- `pi-app-core -> pi-model-resolver`
- `pi-app-core -> pi-provider-registry`

Forbidden:

- `pi-app-core -> pi-headless`
- `pi-app-core -> pi-tui`
- `pi-headless -> pi-tui`
- any Rust crate calling `packages/*` TypeScript.

## TUI Library Choice

Use a proven Rust terminal stack instead of porting the full TypeScript renderer by hand.

Recommended direction:

- `ratatui` for widget/layout rendering.
- `crossterm` for terminal raw mode, alternate screen, input, resize, and teardown.

Reasoning:

- The TS `packages/tui` renderer is large and terminal-specific.
- Phase 5A needs product progress, not a renderer research project.
- `ratatui` makes tests possible through in-memory backends and buffer assertions.
- `crossterm` handles raw-mode lifecycle and common terminal events.

Keep the dependency surface minimal. Do not add image, markdown, or terminal graphics crates in Phase 5A.

## Core Application Extraction

`pi-headless/src/lib.rs` currently owns too much reusable app behavior. Phase 5A should extract enough into `pi-app-core` so TUI and headless share the same runtime setup.

Move or wrap these concerns:

- cwd resolution,
- path/env/settings/auth loading,
- provider/model selection,
- tool policy construction,
- context file loading,
- system prompt construction,
- session selection/open/create/fork,
- runtime construction,
- prompt execution with event sink,
- abort handle access.

Headless output formatting stays in `pi-headless`. TUI rendering stays in `pi-tui`.

The extracted API should be typed around Rust structs rather than CLI args. `clap` remains a CLI concern.

## TUI State Model

The TUI owns a state machine with these top-level states:

- `Idle`: input enabled, no active prompt.
- `Running`: prompt in flight, streaming events into transcript.
- `Aborting`: abort requested, waiting for runtime to settle.
- `Error`: last operation failed, input remains available when safe.
- `Exiting`: terminal teardown in progress.

State data:

- current session id/path,
- cwd,
- provider id,
- model id,
- thinking level,
- enabled tool names,
- transcript entries,
- input buffer,
- active prompt id or local sequence number,
- last error,
- terminal size.

The state machine should be testable without a real terminal.

## Event Model

Use message passing between terminal input and runtime work.

Recommended channels:

- UI input events: keypress, paste, resize, tick, shutdown.
- Runtime events: assistant text, assistant content, thinking, tool call, tool result, stop, error, completed.

The runtime prompt should run in an async task or owned future that reports events back to the UI state machine. Avoid shared mutable runtime state across tasks where a channel can express ownership clearly.

Abort should call the runtime abort handle and transition the UI to `Aborting`.

## Keybindings

Do not hardcode key checks directly in the app loop. Add a Rust keybinding registry with named actions and defaults.

Required Phase 5A actions:

- `submitPrompt`
- `insertNewline`
- `abortPrompt`
- `quit`
- `clearInput`
- `deleteBackward`
- `moveCursorLeft`
- `moveCursorRight`
- `moveCursorStart`
- `moveCursorEnd`

Defaults may mirror the TS app where practical, but the important requirement is configurability by action name.

Custom user keybinding file loading is optional in Phase 5A. The registry must still be designed so settings-backed bindings can be added in a later slice without rewriting input handling.

## Rendering Requirements

Minimum layout:

- transcript area,
- prompt input area,
- one-line footer/status area.

Transcript entries:

- user message,
- assistant text,
- thinking indicator or compact thinking text,
- tool call,
- tool result,
- error.

Footer/status fields:

- provider/model,
- session id or session path hint,
- cwd basename or full cwd when space allows,
- token/message count if available cheaply,
- prompt state: idle/running/aborting/error,
- key hints for submit, abort, quit.

Rendering must degrade cleanly on narrow terminals. Text must not panic or overflow when terminal width is very small.

## Terminal Lifecycle

The crossterm terminal implementation must:

- enter raw mode on startup,
- enter alternate screen unless tests use an in-memory backend,
- hide/show cursor appropriately,
- restore terminal state on normal exit,
- restore terminal state on error,
- restore terminal state after Ctrl-C when possible.

Use RAII-style guards for terminal lifecycle. Tests should cover teardown behavior with a fake backend.

## Error Handling

Errors should be typed and user-facing:

- config/auth/model/session setup errors appear before TUI startup when possible,
- runtime/provider/tool errors appear in the transcript and status area,
- terminal setup errors fail the process with stderr diagnostics,
- TUI event-loop errors restore terminal state before returning.

Secrets must remain redacted in display, debug, transcript, and logs.

## Test Strategy

Required tests:

- `pi-app-core` unit tests for extracted config/runtime/session preparation.
- `pi-headless` regression tests proving text/json/rpc/control behavior still routes as before.
- `pi-tui` unit tests for:
  - input buffer editing,
  - keybinding action resolution,
  - state transitions,
  - transcript updates from runtime events,
  - rendering at narrow and normal widths,
  - abort transition.
- `pi-tui` integration-style tests with a fake runtime and fake terminal backend.
- `pi-cli` smoke tests for:
  - no-args routing to interactive startup through a test hook or non-terminal fallback,
  - prompt args still use headless path,
  - control operations still use control path,
  - `--interactive` conflict validation.

Default tests must not require a real terminal, real provider API, real API key, or paid tokens.

## Manual TUI Smoke

Automated verification remains cargo-only and must not depend on tmux or a real terminal. Manual terminal smoke can use the mock provider:

```bash
tmux new-session -d -s pi-rust-tui-test -x 100 -y 30
tmux send-keys -t pi-rust-tui-test "cd /home/icon/.config/superpowers/worktrees/pi/rust-ai-substrate-reset && PI_CODING_AGENT_DIR=$(mktemp -d) cargo run -p pi-cli -- --mock openai-text" Enter
sleep 3 && tmux capture-pane -t pi-rust-tui-test -p
tmux kill-session -t pi-rust-tui-test
```

## Verification

After code changes:

```bash
cargo fmt --all -- --check
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

Do not run `npm run check` for this phase.

## Acceptance Criteria

- `pi` without prompt/control args starts the Rust TUI path.
- `pi --interactive` starts the same Rust TUI path.
- Headless prompt behavior remains unchanged for text, JSON, RPC, and print modes.
- Phase 4 control operations remain unchanged.
- TUI can submit at least one prompt through Rust runtime using mock provider tests.
- TUI streams assistant/runtime events into transcript state.
- TUI can abort an active prompt.
- TUI exits cleanly and restores terminal state.
- No TypeScript runtime path is added.
- Cargo fmt, workspace tests, and clippy pass.

## Later Phases

- Phase 5B: model/session selectors and basic settings UI.
- Phase 5C: richer markdown, transcript navigation, editing ergonomics, and keybinding settings.
- Phase 5D: auth/login UI and provider setup flows.
- Phase 5E: extension/plugin UI surfaces once the Rust extension runtime exists.
- Phase 6: provider/model matrix migration from `packages/ai`.
