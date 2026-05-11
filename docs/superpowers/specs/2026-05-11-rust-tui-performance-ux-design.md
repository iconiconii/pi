# Rust TUI Performance UX Refactor Spec

Status: Draft for user review
Date: 2026-05-11
Phase: 5C

## Decision

Phase 5C should make the Rust TUI feel usable under realistic coding-agent workloads. Phase 5A created the Rust TUI foundation. Phase 5B made prompt execution non-blocking through a runtime task and channel-driven event loop. The next high-priority work is user-facing performance and navigation: long transcripts, scrollback, session selection, model selection, and reusable selector UI.

This phase must treat performance as a product requirement, not an implementation detail. Coding-agent sessions can produce long assistant messages, tool output, thinking text, and frequent runtime deltas. The TUI must stay responsive while those streams arrive and while the user scrolls, filters, or selects sessions/models.

TypeScript remains reference material only. Do not add a TypeScript fallback, Node bridge, shell-out bridge, or compatibility path.

## Planner And Reviewer Role

This document is intended for another implementer. The coordinator for this phase should act as planner and reviewer, not as the implementation worker.

Reviewer responsibilities:

- Keep the implementation inside the Phase 5C boundary.
- Require tests before behavior changes.
- Require explicit perf baselines before optimization changes.
- Reject render paths that rebuild the full transcript string every frame.
- Reject selector implementations that linearly allocate large result sets on every keypress without measurement.
- Reject direct key checks in app logic; key handling must remain action-based and configurable.
- Reject TypeScript runtime paths or provider expansion work.

## Current State

The Rust TUI currently has:

- `TuiApp` state for input, transcript, provider/model IDs, and prompt state.
- `Transcript` entries for user, assistant, thinking, tool calls, tool results, and errors.
- `render_app()` using `ratatui` and `TestBackend`.
- `RuntimeController` that runs prompts in spawned tasks and streams events through channels.
- Perf smoke tests for render, runtime events, and mock runtime task overhead.

Known limitations:

- `render_app()` still turns all transcript entries into one `String` before rendering.
- There is no transcript viewport, scroll state, or follow-tail behavior.
- There is no reusable list/overlay/select component.
- TUI always starts from `TuiOptions::session_selection`, and the visible app has no session picker.
- TUI has no visible model picker.
- Current perf tests cover 100 transcript exchanges, not large coding-agent sessions.

## Goals

- Keep the TUI responsive with large transcripts.
- Add transcript viewport and scrollback behavior.
- Add reusable selector state/rendering for session and model selection.
- Add a session selector that reuses Rust session listing/resolution.
- Add a model selector that reuses Rust provider registry/model resolver data.
- Preserve the async runtime loop from Phase 5B.
- Add performance tests with explicit budgets for long transcripts, high-frequency event streams, selector filtering, and render loops.
- Keep all default tests local, deterministic, and token-free.

## Non-Goals

- No auth/login UI.
- No provider matrix expansion.
- No extension/plugin UI.
- No full markdown renderer.
- No TypeScript `Editor` parity in this phase.
- No prompt autocomplete, paste-marker compression, kill ring, undo stack, prompt history, or sticky editor cursor column migration.
- No image rendering.
- No external editor integration.
- No settings editor.
- No TypeScript fallback or bridge.
- No real provider calls in tests.
- No broad visual redesign beyond what is needed for scrollback and selectors.

## Product Boundary

Phase 5C should deliver a visibly better Rust TUI:

1. A user can run the Rust TUI and interact with long transcripts without lag.
2. A user can scroll transcript history and return to live follow-tail mode.
3. A user can open a session selector, filter sessions, choose an existing session, and continue from it.
4. A user can open a model selector, filter available Rust-supported models, and start or switch before prompt submission.
5. Selector interactions stay responsive even with large local lists.

If an operation is not supported yet, it should be absent or produce a typed Rust error. It must not fall back to TypeScript.

## TypeScript TUI Reference Boundary

`packages/tui/src` is useful reference material, but Phase 5C should not port the whole package.

Reference behavior to carry forward now:

- `select-list.ts`: visible range, selected row, filter, cancel/confirm, scroll indicator, width-aware truncation.
- `settings-list.ts`: search input and submenu patterns as future reference only.
- `utils.ts`: ANSI-aware wrapping/truncation and visible-width correctness as design constraints.
- `tui.ts`: overlay/focus concepts as product reference, not a requirement to reimplement differential rendering.

Reference behavior explicitly deferred:

- `components/editor.ts`: multiline prompt editor, autocomplete, paste-marker handling, prompt history, kill ring, undo, sticky vertical cursor movement.
- `keys.ts` full raw-sequence parser: Kitty CSI-u, xterm `modifyOtherKeys`, key release/repeat, and non-Latin base-layout handling.
- `terminal-image.ts` and `components/image.ts`.
- Full markdown rendering from `components/markdown.ts`.

The Rust TUI should continue using its current simplified input model in Phase 5C. This keeps the performance work focused on transcript rendering and selector responsiveness.

## Resolved Design Decisions

### Model Switching

Model selection is allowed only when the runtime is not `Running` or `Aborting`. A confirmed model selection applies to the next prompt. If the selected session already has messages, the TUI should record a Rust session metadata entry for the model change before the next prompt. If current runtime APIs cannot safely mutate the model in place, the implementation should rebuild the idle runtime with the selected provider/model and the same session store.

Running model switches return a typed busy error and must not clear input, mutate selector state, or change the active model.

### Session Switching

Session selection opens the selected session in place by default. Forking is deferred to a later explicit action. Confirming a session selection is allowed only while idle; running session switches return a typed busy error.

The selector should list lightweight session summaries first. It should open the selected session only after confirm, then rebuild the idle runtime from that session. If the session header cwd differs from the current process cwd, the session header cwd remains authoritative for that session.

### Default Keybindings

All behavior must go through `TuiAction` and `Keymap`; no business logic should hardcode terminal keys. Phase 5C should add mode-aware actions for transcript scrolling and selector navigation.

Recommended defaults:

- Transcript scroll: `pageup`, `pagedown`, `ctrl+home`, `ctrl+end`.
- Open session selector: `ctrl+s`.
- Open model selector: `ctrl+m`.
- Selector move: `up`, `down`, `pageup`, `pagedown`, `home`, `end`.
- Selector confirm/cancel: `enter`, `escape`.
- Selector query delete: `backspace`.

Selector mode may reuse keys that mean something different in normal input mode, but the keymap layer must still resolve them to explicit selector actions.

### Scrollback Unit

Scrollback uses visual wrapped lines as the primary unit. Transcript storage remains semantic message entries, but viewport positioning, page movement, and render slicing use cached wrapped lines. Message-level jumps are deferred.

Width changes invalidate wrapping caches. Appending assistant or thinking deltas invalidates only the active entry, not the whole transcript.

## Architecture

### Transcript Viewport

Introduce a viewport model separate from transcript storage.

Suggested modules:

- `crates/pi-tui/src/viewport.rs`
- `crates/pi-tui/src/selector.rs`

`Transcript` remains the append-only semantic transcript. The viewport layer should answer: given terminal width, height, transcript entries, and scroll state, what visible lines should be rendered?

Recommended state:

```rust
pub struct TranscriptViewport {
    follow_tail: bool,
    scroll_offset_lines: usize,
}
```

Recommended behavior:

- New runtime output keeps the viewport at the bottom when `follow_tail == true`.
- User scroll-up disables follow-tail and increases `scroll_offset_lines`.
- User scroll-down decreases `scroll_offset_lines`.
- Reaching the bottom re-enables follow-tail.
- Resize keeps the same logical bottom/follow-tail behavior rather than panicking or jumping incoherently.

The render path must not rebuild a full transcript string for every frame. It should render only the visible window plus a small overscan if needed.

### Transcript Render Cache

Long transcript performance should be handled deliberately. Recommended shape:

```rust
pub struct TranscriptRenderCache {
    width: u16,
    entry_versions: Vec<u64>,
    wrapped_entries: Vec<CachedEntry>,
    prefix_line_counts: Vec<usize>,
}
```

The exact data structure may change, but the implementation must satisfy these constraints:

- Wrapping depends on terminal width and must invalidate on width changes.
- Appending a runtime delta should invalidate only the affected entry, not the whole transcript.
- Viewport lookup should be proportional to visible rows plus logarithmic or bounded lookup overhead, not proportional to total transcript text.
- The cache must have tests around width invalidation, assistant text append, and scroll offset mapping.

If the implementer chooses a simpler first version, it must still pass the large-transcript perf budgets. Otherwise it should be rejected.

### Reusable Selector

Create a reusable selector model before adding session/model-specific selectors.

Suggested state:

```rust
pub struct SelectorState<T> {
    items: Vec<T>,
    filtered_indices: Vec<usize>,
    query: String,
    selected: usize,
    viewport_offset: usize,
}
```

Required behavior:

- Open/close selector overlays through `TuiAction`.
- Type to filter.
- Move selection up/down/page up/page down/home/end.
- Confirm selected item.
- Cancel without changing app state.
- Preserve scroll position and selection inside filtered results.
- Render empty state without layout shift.

Filtering should be measured. For Phase 5C, deterministic case-insensitive substring matching is enough. Fuzzy ranking is deferred unless it fits the budget without new complexity.

### Session Selector

Reuse existing Rust session control behavior rather than reimplementing filesystem logic in TUI.

Relevant Rust paths:

- `crates/pi-session/src/store.rs`
- `crates/pi-headless/src/session_control.rs`
- `crates/pi-app-core/src/session.rs`

Target behavior:

- Open selector from a configurable action.
- List sessions from the configured session directory.
- Show session id/name/cwd/message count/modified time in a compact row.
- Filter by id, name, cwd, or path.
- Confirm opens that session as the active runtime session for future prompts.
- If a prompt is running, session switching is disabled or returns a typed busy error.

The design should prefer extracting reusable session listing/opening into `pi-app-core` if `pi-headless` owns too much of it. `pi-tui` must not depend on `pi-headless`.

### Model Selector

Reuse the Rust provider/model registry.

Relevant Rust paths:

- `crates/pi-provider-registry`
- `crates/pi-model-resolver`
- `crates/pi-headless/src/model_output.rs`
- `crates/pi-app-core/src/runtime_factory.rs`

Target behavior:

- Open selector from a configurable action.
- List Rust-supported provider/model rows.
- Filter by provider id, provider display name, model id, or display name.
- Confirm changes selected provider/model for the next prompt.
- If a prompt is running, model switching is disabled or returns a typed busy error.
- No provider expansion is required in this phase.

Changing model for an existing session should produce the same Rust session metadata behavior used by headless/runtime paths. Runtime mutation should happen only while idle.

## Input And Keymap

Extend `TuiAction` rather than hardcoding keys in handlers.

Suggested new actions:

- `ScrollTranscriptUp`
- `ScrollTranscriptDown`
- `ScrollTranscriptPageUp`
- `ScrollTranscriptPageDown`
- `ScrollTranscriptToTop`
- `ScrollTranscriptToBottom`
- `OpenSessionSelector`
- `OpenModelSelector`
- `SelectorMoveUp`
- `SelectorMoveDown`
- `SelectorPageUp`
- `SelectorPageDown`
- `SelectorConfirm`
- `SelectorCancel`
- `SelectorBackspace`

Default key choices are implementation details, but they must live in the keymap defaults. Tests should verify action resolution and duplicate binding detection.

Do not migrate the TypeScript `Editor` keybinding surface in Phase 5C. Keep prompt input simple and treat the full editor as a separate future refactor.

## Performance Requirements

These budgets are part of acceptance. They may be adjusted only with measured evidence and reviewer approval.

### Render Budgets

- Render 1,000 frames with a 10,000-entry transcript under 2,500 ms on `TestBackend`.
- Render 1,000 frames while scrolled away from bottom under 2,500 ms.
- Render after appending 10,000 assistant deltas without rebuilding unchanged entries.

### Event Budgets

- Apply 50,000 assistant text runtime events under 1,000 ms.
- Applying runtime events must not allocate a new transcript entry per text delta when appending to the current assistant message.

### Selector Budgets

- Filter 10,000 session rows under 50 ms for a representative query.
- Move selection 10,000 times under 100 ms.
- Render 1,000 selector frames with 10,000 items under 1,500 ms.

### Memory And Allocation Guidance

- Avoid per-frame `Vec<String>` construction for the full transcript.
- Avoid cloning every selector item on each filter.
- Store filtered indices instead of filtered cloned items.
- Prefer invalidating only changed transcript entries.
- Keep benchmarks deterministic and token-free.

## Error Handling

- Session listing failure should display a typed error in the selector/status area without crashing the TUI.
- Session open failure should keep the current session active.
- Model selection failure should keep the current provider/model active.
- Selector cancel must leave app state unchanged.
- Runtime busy errors must not clear input or mutate selectors.
- Terminal resize must not panic with very small dimensions.

## Testing Strategy

Default tests remain Cargo-only and token-free.

Required unit tests:

- Viewport starts in follow-tail mode.
- Scroll up disables follow-tail.
- Scroll to bottom re-enables follow-tail.
- Resize invalidates render cache without losing logical position.
- Appending assistant deltas invalidates only the active assistant entry.
- Selector filters without cloning items into result rows.
- Selector preserves valid selection when query changes.
- Selector cancel leaves app state unchanged.
- Session selector rejects switching while runtime is running.
- Model selector rejects switching while runtime is running.

Required render tests:

- Long transcript only renders visible content.
- Scrolled transcript shows older content and not only tail content.
- Session selector renders rows, query, selected row, and empty state.
- Model selector renders rows, query, selected row, and empty state.
- Narrow terminal widths do not panic or overlap key UI text incoherently.

Required performance tests:

- `long_transcript_render_1000_frames_under_budget`
- `scrolled_transcript_render_1000_frames_under_budget`
- `runtime_events_50000_under_budget`
- `session_selector_filters_10000_rows_under_budget`
- `selector_navigation_10000_steps_under_budget`
- `selector_render_1000_frames_under_budget`

Ignored perf smoke tests are acceptable, but they must be easy to run with:

```bash
cargo test -p pi-tui --test perf -- --ignored --nocapture
```

## Verification

After code changes:

```bash
cargo fmt --all -- --check
cargo test -p pi-tui
cargo test -p pi-tui --test perf -- --ignored --nocapture
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

Do not run `npm run check` for this phase unless the coordinator explicitly changes the gate.

## Acceptance Criteria

- Long transcript rendering is viewport/window based.
- The render path no longer constructs a full transcript string every frame.
- User can scroll transcript history and return to live tail.
- User can open, filter, cancel, and confirm session selection.
- User can open, filter, cancel, and confirm model selection within the supported Rust provider set.
- Runtime prompt streaming remains non-blocking.
- Prompt abort behavior from Phase 5B remains intact.
- No TypeScript runtime path is added.
- Cargo fmt, pi-tui tests, workspace tests, clippy, and perf smoke pass.
- Perf output is included in the implementation handoff.

## Later Phases

- Phase 5D: auth/login UI and provider setup flows.
- Phase 5E: Rust prompt editor parity with the TypeScript `Editor`.
- Phase 5F: markdown rendering and richer message presentation.
- Phase 5G: settings/keybinding editor.
- Phase 6: migrate more `packages/ai` providers and model generation into Rust.
- Phase 7: Rust extension/plugin and skill runtime.
- Phase 8: delete or archive superseded TypeScript runtime packages.

## Open Questions

- None for Phase 5C.
