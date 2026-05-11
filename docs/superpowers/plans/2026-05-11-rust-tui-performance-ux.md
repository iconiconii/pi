# Rust TUI Performance UX Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add high-performance Rust TUI scrollback, transcript windowing, selector infrastructure, session selection, and model selection without migrating the TypeScript `Editor`.

**Architecture:** Keep `TuiApp` as the state owner, add focused viewport and selector modules, and keep rendering bounded to visible rows. Session/model selectors reuse Rust app-core/session/provider data and rebuild idle runtime state only after confirmed selection. Prompt input remains the current simplified Rust input buffer.

**Tech Stack:** Rust 2024, `ratatui`, `crossterm`, `tokio`, `pi-tui`, `pi-app-core`, `pi-session`, `pi-provider-registry`, `pi-model-resolver`.

---

## Source Mapping Rule

Read these files before implementation:

- `docs/superpowers/specs/2026-05-11-rust-tui-performance-ux-design.md`
- `crates/pi-tui/src/app.rs`
- `crates/pi-tui/src/transcript.rs`
- `crates/pi-tui/src/view.rs`
- `crates/pi-tui/src/keymap.rs`
- `crates/pi-tui/src/event_loop.rs`
- `crates/pi-tui/src/runtime_task.rs`
- `crates/pi-tui/tests/perf.rs`
- `crates/pi-session/src/store.rs`
- `crates/pi-app-core/src/prompt_run.rs`
- `crates/pi-provider-registry/src/registry.rs`
- `crates/pi-model-resolver/src/resolver.rs`
- `packages/tui/src/components/select-list.ts`
- `packages/tui/src/tui.ts`
- `packages/tui/src/utils.ts`

Reference only, do not port in this phase:

- `packages/tui/src/components/editor.ts`
- `packages/tui/src/autocomplete.ts`
- `packages/tui/src/terminal-image.ts`
- `packages/tui/src/components/markdown.ts`
- Full `packages/tui/src/keys.ts` raw sequence parser.

## Scope Decisions

- Implement Phase 5C only.
- Do not migrate TypeScript `Editor` parity.
- Do not add prompt autocomplete, paste markers, kill ring, undo, prompt history, or sticky editor cursor.
- Do not add auth/login UI.
- Do not expand provider support.
- Do not add TypeScript fallback or bridge.
- Do not run `npm run check`.
- Do not commit unless the coordinator explicitly asks.

## File Structure

Create:

- `crates/pi-tui/src/viewport.rs`: transcript viewport state, wrapped-line cache, visible row selection.
- `crates/pi-tui/src/selector.rs`: reusable selector state, filtering, navigation, visible-row calculation.
- `crates/pi-tui/tests/viewport.rs`: viewport/cache behavior tests.
- `crates/pi-tui/tests/selector.rs`: selector behavior tests.

Modify:

- `crates/pi-tui/src/lib.rs`: export new modules and wire event-loop actions.
- `crates/pi-tui/src/app.rs`: store viewport/selector state and expose action handlers.
- `crates/pi-tui/src/transcript.rs`: add entry versioning or changed-entry tracking needed by render cache.
- `crates/pi-tui/src/view.rs`: render visible transcript rows and selector overlays.
- `crates/pi-tui/src/keymap.rs`: add scroll and selector actions.
- `crates/pi-tui/src/event_loop.rs`: support session/model selection commands and busy errors.
- `crates/pi-tui/src/error.rs`: add typed selector/session/model errors as needed.
- `crates/pi-tui/tests/app.rs`: app state and action tests.
- `crates/pi-tui/tests/keymap.rs`: default binding and conflict tests.
- `crates/pi-tui/tests/view.rs`: render tests for viewport and selector overlays.
- `crates/pi-tui/tests/event_loop.rs`: session/model selector integration tests.
- `crates/pi-tui/tests/perf.rs`: long transcript and selector perf smoke.
- `crates/pi-app-core/src/session.rs` or a new `crates/pi-app-core/src/session_listing.rs`: reusable session listing/opening if TUI needs logic currently only in headless.
- `crates/pi-app-core/src/prompt_run.rs`: idle runtime rebuild helper if required for session/model selection.

Do not modify:

- `packages/*`.
- `crates/pi-headless/*`, except if extracting duplicated session/model helpers into `pi-app-core` requires a narrow import update.

## Reviewer Gates

Reject the implementation if:

- `view.rs` rebuilds a full transcript string on every frame.
- Selector filtering clones full items into a filtered list on every keypress.
- Session/model changes are allowed while runtime is `Running` or `Aborting`.
- Prompt input is expanded into TypeScript `Editor` parity in this phase.
- New key behavior bypasses `TuiAction`/`Keymap`.
- Tests require real provider calls, real API keys, or paid tokens.
- TypeScript runtime paths are introduced.

After each task, implementer must report:

- exact files changed,
- test commands and output,
- perf numbers when a perf task is touched,
- any deviation from this plan.

---

## Task 0: Baseline Audit And Perf Guard Tests

**Files:**

- Modify: `crates/pi-tui/tests/perf.rs`
- Read: `crates/pi-tui/src/view.rs`
- Read: `crates/pi-tui/src/transcript.rs`
- Read: `packages/tui/src/components/select-list.ts`
- Read: `packages/tui/src/utils.ts`

- [ ] Confirm current `render_app()` formats all transcript entries each frame.
- [ ] Add ignored perf tests that express the target budgets before implementation:

```rust
#[test]
#[ignore = "performance smoke; run explicitly with --ignored --nocapture"]
fn long_transcript_render_1000_frames_under_budget() {
    // Build 10_000 transcript entries.
    // Render 1_000 frames on TestBackend(100, 30).
    // Expected after implementation: elapsed < 2_500 ms.
}

#[test]
#[ignore = "performance smoke; run explicitly with --ignored --nocapture"]
fn scrolled_transcript_render_1000_frames_under_budget() {
    // Build 10_000 transcript entries.
    // Scroll away from tail.
    // Render 1_000 frames on TestBackend(100, 30).
    // Expected after implementation: elapsed < 2_500 ms.
}

#[test]
#[ignore = "performance smoke; run explicitly with --ignored --nocapture"]
fn runtime_events_50000_under_budget() {
    // Apply 50_000 AssistantText events to one running app.
    // Expected: elapsed < 1_000 ms and assistant deltas append to one entry.
}
```

- [ ] Run:

```bash
cargo test -p pi-tui --test perf -- --ignored --nocapture
```

Expected: existing perf tests pass; new long-transcript budget may fail before optimization. Record the number.

Reviewer check:

- Baseline numbers are included in the task summary.
- New tests are deterministic and token-free.

---

## Task 1: Add Transcript Viewport State

**Files:**

- Create: `crates/pi-tui/src/viewport.rs`
- Create: `crates/pi-tui/tests/viewport.rs`
- Modify: `crates/pi-tui/src/lib.rs`
- Modify: `crates/pi-tui/src/app.rs`

- [ ] Write failing viewport tests:

```rust
#[test]
fn viewport_starts_following_tail() {
    let viewport = TranscriptViewport::default();
    assert!(viewport.is_following_tail());
    assert_eq!(viewport.scroll_offset_lines(), 0);
}

#[test]
fn scroll_up_disables_follow_tail() {
    let mut viewport = TranscriptViewport::default();
    viewport.scroll_up(3);
    assert!(!viewport.is_following_tail());
    assert_eq!(viewport.scroll_offset_lines(), 3);
}

#[test]
fn scroll_to_bottom_reenables_follow_tail() {
    let mut viewport = TranscriptViewport::default();
    viewport.scroll_up(10);
    viewport.scroll_to_bottom();
    assert!(viewport.is_following_tail());
    assert_eq!(viewport.scroll_offset_lines(), 0);
}
```

- [ ] Run:

```bash
cargo test -p pi-tui --test viewport
```

Expected: FAIL because `viewport` module does not exist.

- [ ] Implement `TranscriptViewport` with follow-tail state and line offset.
- [ ] Add `TuiApp` ownership of `TranscriptViewport`.
- [ ] Re-run:

```bash
cargo test -p pi-tui --test viewport
cargo test -p pi-tui --test app
```

Expected: PASS.

Reviewer check:

- Viewport state is independent from transcript storage.
- No rendering code is mixed into the viewport state methods.

---

## Task 2: Add Wrapped Transcript Render Cache

**Files:**

- Modify: `crates/pi-tui/src/transcript.rs`
- Modify: `crates/pi-tui/src/viewport.rs`
- Modify: `crates/pi-tui/tests/viewport.rs`

- [ ] Add failing cache tests:

```rust
#[test]
fn cache_invalidates_when_width_changes() {
    // Build transcript with long line.
    // Render visible rows at width 80, then width 40.
    // Assert wrapped line counts differ and cache width updates.
}

#[test]
fn appending_assistant_delta_invalidates_only_last_entry() {
    // Build transcript with user + assistant.
    // Prime cache.
    // Append assistant text.
    // Assert only the assistant entry version changes.
}

#[test]
fn visible_rows_are_bounded_to_viewport_height() {
    // Build 1_000 entries.
    // Request visible rows for height 20.
    // Assert returned rows <= 20 and tail content is present in follow-tail mode.
}
```

- [ ] Run:

```bash
cargo test -p pi-tui --test viewport
```

Expected: FAIL.

- [ ] Add transcript entry version tracking. A simple acceptable shape is:

```rust
pub struct TranscriptEntryRecord {
    pub entry: TranscriptEntry,
    pub version: u64,
}
```

Keep public read APIs ergonomic and update existing tests as needed.

- [ ] Implement cache invalidation by width and entry version.
- [ ] Implement visible-row lookup using wrapped visual lines. The hot path must return only visible rows plus bounded overhead.
- [ ] Re-run:

```bash
cargo test -p pi-tui --test viewport
cargo test -p pi-tui --test app
cargo test -p pi-tui --test event_loop
```

Expected: PASS.

Reviewer check:

- No full transcript `String` is built for viewport rendering.
- Appending assistant text does not create a new transcript entry for every delta.

---

## Task 3: Render Viewport And Wire Scroll Actions

**Files:**

- Modify: `crates/pi-tui/src/keymap.rs`
- Modify: `crates/pi-tui/src/app.rs`
- Modify: `crates/pi-tui/src/view.rs`
- Modify: `crates/pi-tui/src/lib.rs`
- Modify: `crates/pi-tui/tests/keymap.rs`
- Modify: `crates/pi-tui/tests/app.rs`
- Modify: `crates/pi-tui/tests/view.rs`
- Modify: `crates/pi-tui/tests/perf.rs`

- [ ] Add keymap tests for:

```rust
assert_eq!(keymap.resolve("pageup"), Some(TuiAction::ScrollTranscriptPageUp));
assert_eq!(keymap.resolve("pagedown"), Some(TuiAction::ScrollTranscriptPageDown));
assert_eq!(keymap.resolve("ctrl+home"), Some(TuiAction::ScrollTranscriptToTop));
assert_eq!(keymap.resolve("ctrl+end"), Some(TuiAction::ScrollTranscriptToBottom));
```

- [ ] Add app tests for scroll actions changing viewport state.
- [ ] Add view tests:

```rust
#[test]
fn long_transcript_renders_tail_when_following() {
    // Build many entries.
    // Render small height.
    // Assert newest content is visible and oldest content is not.
}

#[test]
fn scrolled_transcript_renders_older_content() {
    // Scroll up.
    // Assert older content is visible and tail-only content is not.
}
```

- [ ] Run targeted tests and verify they fail.
- [ ] Implement key actions and app handlers.
- [ ] Change `render_app()` to ask viewport/cache for visible transcript rows.
- [ ] Remove or stop using the full-transcript `transcript_text()` path.
- [ ] Run:

```bash
cargo test -p pi-tui --test keymap
cargo test -p pi-tui --test app
cargo test -p pi-tui --test view
cargo test -p pi-tui --test perf -- --ignored --nocapture
```

Expected: PASS, including long transcript render budgets.

Reviewer check:

- Render work is bounded to visible rows.
- Scroll action handling stays action-based.
- Existing Phase 5B abort/submit behavior still works.

---

## Task 4: Add Reusable Selector State

**Files:**

- Create: `crates/pi-tui/src/selector.rs`
- Create: `crates/pi-tui/tests/selector.rs`
- Modify: `crates/pi-tui/src/lib.rs`
- Modify: `crates/pi-tui/src/keymap.rs`
- Modify: `crates/pi-tui/tests/keymap.rs`
- Modify: `crates/pi-tui/tests/perf.rs`

- [ ] Write failing selector tests:

```rust
#[test]
fn selector_filters_by_query_without_cloning_items() {
    // Use item ids and filtered indices.
    // Assert matching rows are indices into original item Vec.
}

#[test]
fn selector_preserves_valid_selection_when_query_changes() {
    // Select an item, narrow query, assert selected index is clamped.
}

#[test]
fn selector_navigation_wraps_or_clamps_consistently() {
    // Define expected behavior and test up/down/page/home/end.
}
```

- [ ] Add perf tests:

```rust
#[test]
#[ignore = "performance smoke; run explicitly with --ignored --nocapture"]
fn session_selector_filters_10000_rows_under_budget() {
    // Build 10_000 selector rows.
    // Filter representative query.
    // Assert elapsed < 50 ms.
}

#[test]
#[ignore = "performance smoke; run explicitly with --ignored --nocapture"]
fn selector_navigation_10000_steps_under_budget() {
    // Move selection 10_000 times.
    // Assert elapsed < 100 ms.
}
```

- [ ] Run:

```bash
cargo test -p pi-tui --test selector
```

Expected: FAIL.

- [ ] Implement `SelectorState<T>` with `items`, `filtered_indices`, `query`, `selected`, and `viewport_offset`.
- [ ] Use case-insensitive substring matching for Phase 5C.
- [ ] Store filtered indices, not cloned filtered items.
- [ ] Re-run:

```bash
cargo test -p pi-tui --test selector
cargo test -p pi-tui --test perf -- --ignored --nocapture
```

Expected: PASS.

Reviewer check:

- Filtering does not clone all row data.
- Navigation is O(1).

---

## Task 5: Render Selector Overlay

**Files:**

- Modify: `crates/pi-tui/src/app.rs`
- Modify: `crates/pi-tui/src/view.rs`
- Modify: `crates/pi-tui/src/keymap.rs`
- Modify: `crates/pi-tui/tests/view.rs`
- Modify: `crates/pi-tui/tests/perf.rs`

- [ ] Add render tests for selector rows, selected row, query, empty state, and narrow width.
- [ ] Add perf test:

```rust
#[test]
#[ignore = "performance smoke; run explicitly with --ignored --nocapture"]
fn selector_render_1000_frames_under_budget() {
    // Render selector overlay with 10_000 backing items.
    // Assert 1_000 frames < 1_500 ms.
}
```

- [ ] Run targeted tests and verify they fail.
- [ ] Implement selector overlay rendering in `view.rs`.
- [ ] Keep overlay row rendering bounded to visible selector rows.
- [ ] Re-run:

```bash
cargo test -p pi-tui --test view
cargo test -p pi-tui --test perf -- --ignored --nocapture
```

Expected: PASS.

Reviewer check:

- The overlay does not render all 10,000 items.
- Text truncates within terminal width.

---

## Task 6: Add Session Selector

**Files:**

- Modify: `crates/pi-tui/src/app.rs`
- Modify: `crates/pi-tui/src/event_loop.rs`
- Modify: `crates/pi-tui/src/error.rs`
- Modify: `crates/pi-tui/tests/event_loop.rs`
- Modify as needed: `crates/pi-app-core/src/session.rs`

- [ ] Add tests:

```rust
#[tokio::test]
async fn session_selector_rejects_switch_while_running() {
    // Submit prompt, open/confirm session selection.
    // Assert typed busy error and current session/runtime unchanged.
}

#[tokio::test]
async fn confirming_session_selector_rebuilds_idle_runtime() {
    // Create two temp sessions.
    // Start TuiSession idle.
    // Confirm second session.
    // Assert subsequent prompt writes to selected session.
}
```

- [ ] Run:

```bash
cargo test -p pi-tui --test event_loop
```

Expected: FAIL.

- [ ] Extract reusable session summary/open helper into `pi-app-core` if needed. Do not make `pi-tui` depend on `pi-headless`.
- [ ] Add app state for active session selector.
- [ ] Confirm selection only while idle.
- [ ] Rebuild idle runtime from selected session.
- [ ] Re-run:

```bash
cargo test -p pi-tui --test event_loop
cargo test --workspace
```

Expected: PASS.

Reviewer check:

- Session switch is in-place by default.
- Forking is not added.
- Running switch leaves input, runtime, and selector state safe.

---

## Task 7: Add Model Selector

**Files:**

- Modify: `crates/pi-tui/src/app.rs`
- Modify: `crates/pi-tui/src/event_loop.rs`
- Modify: `crates/pi-tui/src/error.rs`
- Modify: `crates/pi-tui/tests/event_loop.rs`
- Modify as needed: `crates/pi-app-core/src/prompt_run.rs`

- [ ] Add tests:

```rust
#[tokio::test]
async fn model_selector_rejects_switch_while_running() {
    // Submit prompt, attempt confirm model selection.
    // Assert typed busy error and active model unchanged.
}

#[tokio::test]
async fn confirming_model_selector_updates_next_prompt_model() {
    // Start idle TuiSession with mock provider/model choices.
    // Confirm model selection.
    // Submit prompt.
    // Assert runtime/request uses selected model.
}
```

- [ ] Run:

```bash
cargo test -p pi-tui --test event_loop
```

Expected: FAIL.

- [ ] Build selector rows from Rust-supported provider/model registry.
- [ ] Confirm selection only while idle.
- [ ] Rebuild idle runtime or add a narrow idle runtime update API.
- [ ] Record model change metadata in the session before next prompt if supported by current Rust session types.
- [ ] Re-run:

```bash
cargo test -p pi-tui --test event_loop
cargo test --workspace
```

Expected: PASS.

Reviewer check:

- Model selection applies to the next prompt.
- Provider support is not expanded.
- Existing runtime session continuity remains intact.

---

## Task 8: Final Verification And Handoff

**Files:**

- Modify: task summary only.

- [ ] Run:

```bash
cargo fmt --all -- --check
cargo test -p pi-tui
cargo test -p pi-tui --test perf -- --ignored --nocapture
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

Expected: PASS.

- [ ] Include perf output in the implementation handoff:

```text
long_transcript_render_1000_frames_under_budget: <elapsed>
scrolled_transcript_render_1000_frames_under_budget: <elapsed>
runtime_events_50000_under_budget: <elapsed>
session_selector_filters_10000_rows_under_budget: <elapsed>
selector_navigation_10000_steps_under_budget: <elapsed>
selector_render_1000_frames_under_budget: <elapsed>
```

- [ ] Confirm these non-goals remain untouched:

```text
No TS Editor parity
No autocomplete migration
No prompt history migration
No provider matrix expansion
No auth/login UI
No TypeScript fallback
```

Reviewer check:

- Verification is fresh after final code changes.
- Worktree contains only Phase 5C files.
- No commit is made unless coordinator asks.
