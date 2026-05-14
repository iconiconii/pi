# Rust Session Tree, Slash Control, and Compaction Foundation Refactor Spec

Status: Draft implementation contract; direction approved by user
Date: 2026-05-12
Phase: 5E

## Decision

Phase 5E should make the Rust implementation viable for long-running coding sessions by migrating the core session tree, branch navigation, slash control surface, and manual compaction foundation from the TypeScript `pi` implementation.

The previous Rust phases created a working AI substrate, OpenAI streaming provider, headless CLI/RPC path, session persistence, terminal UI, non-blocking TUI runtime loop, high-performance transcript rendering, and Rust-native OpenAI auth setup. The next highest-value gap is not another provider or a full editor port. It is the session control layer that lets users keep working in large sessions: inspect the tree, fork from earlier work, start or resume sessions from the TUI, name sessions, and compact long context without TypeScript.

This phase is intentionally centered on durable session behavior and minimal command entry. It should not migrate the TypeScript editor, autocomplete system, extension runtime, HTML export, sharing, image rendering, or multi-provider matrix.

TypeScript remains reference material only. Do not add a TypeScript fallback, Node bridge, shell-out bridge, compatibility wrapper, or degraded TS path.

## Planner And Reviewer Role

The coordinator should act as planner and reviewer. Implementation should be delegated task-by-task after this spec is converted into a plan.

Reviewer responsibilities:

- Keep the implementation inside the Phase 5E boundary.
- Require tests before behavior changes.
- Reject TypeScript runtime paths, Node bridges, or compatibility shims.
- Reject session rewrites that drop branches, labels, compaction metadata, or unknown raw data that should be preserved.
- Reject compaction flows that can run while a prompt is running.
- Reject slash commands that bypass `TuiAction`, configurable key handling, or typed command dispatch.
- Reject real provider calls in default tests.
- Require session tree and compaction tests to include TypeScript fixture compatibility.
- Require performance checks for large session trees and large transcript rendering.

## Current State

The Rust workspace currently has:

- `pi-ai-types`, `pi-ai-provider`, `pi-provider-openai`, and `pi-provider-registry` for provider-independent stream contracts plus live OpenAI support.
- `pi-agent-runtime` for provider/tool/session prompt execution.
- `pi-tools` for `read`, `write`, `edit`, `ls`, `find`, `grep`, and `bash`.
- `pi-session` for JSONL session headers, messages, model changes, thinking-level changes, session info, active branch selection, session listing, and basic fork-to-new-file.
- `pi-app-core` for config, session selection, prompt preparation, provider setup, system prompt construction, and tool policy.
- `pi-headless` for text/json/rpc modes, config check, model/session controls, session export, prompt input, and tool policy.
- `pi-tui` for terminal lifecycle, transcript rendering, input buffer, selectors, model/session selectors, auth setup, non-blocking prompt tasks, and runtime rebuilds while idle.

Known limitations compared with the TypeScript implementation:

- `pi-session` does not model `compaction`, `branch_summary`, `label`, `custom`, or `custom_message` entries.
- Rust active context does not include compaction summaries or branch summaries.
- Rust can list and open sessions, but cannot navigate the full tree in TUI or RPC.
- Rust can fork active branches, but does not yet support branch-from-entry, clone-current-branch semantics, label-aware trees, or summary-assisted branch entries.
- Rust has no slash command parser or registry. Control features are only direct key actions.
- Rust has no manual or automatic compaction.
- Rust has no compaction settings beyond reading `defaultThinkingLevel`.
- Rust TUI cannot run `/compact`, `/tree`, `/fork`, `/new`, `/name`, or `/resume`.
- Rust session export is text/json only and does not cover HTML or sharing. That remains out of scope here.

## Goals

- Extend Rust session data modeling to cover the session entries required for tree navigation and compaction.
- Preserve TypeScript session compatibility for supported entries and tolerate unimplemented extension-oriented entries without losing existing session data.
- Add session tree APIs with label metadata, active path resolution, branch switching, branch-from-entry, clone-current-branch, and session naming.
- Add compaction preparation logic: estimate context tokens, choose a safe cut point, preserve recent messages, and include prior compaction summaries.
- Add manual Rust compaction that summarizes old context through the existing provider/runtime substrate and appends a `compaction` entry.
- Add branch summary append support for fork/tree flows where the user chooses to summarize an abandoned path.
- Add a minimal slash command substrate for Rust TUI and headless/RPC control commands.
- Add TUI-visible flows for `/compact`, `/tree`, `/fork`, `/new`, `/name`, and `/resume` without migrating the TypeScript editor/autocomplete system.
- Preserve existing auth, model selection, prompt, tool, session list, RPC, and performance behavior.
- Keep all default tests local, deterministic, and token-free.

## Non-Goals

- No TypeScript fallback, bridge, or shell-out.
- No full TypeScript editor parity.
- No slash autocomplete dropdown or file path autocomplete.
- No extension runtime, extension tools, extension slash commands, extension renderers, extension event hooks, or custom editor factories.
- No multi-provider migration.
- No OAuth, browser login, or subscription auth.
- No HTML export, GitHub gist sharing, clipboard integration, image paste, inline image rendering, or image resizing.
- No automatic background compaction after every prompt in this phase unless it is only a disabled-by-default internal hook.
- No real provider calls in default tests.
- No destructive session rewrite or branch pruning.

## Product Boundary

Phase 5E should deliver a visible Rust session control loop:

1. A user can type a slash command into the Rust TUI prompt input and execute a known Rust command.
2. `/tree` opens a selector showing the current session tree, labels, entry roles, and the active path.
3. Selecting a tree entry can switch the active leaf only while the runtime is idle.
4. `/fork` can create a new branch from a selected prior user-visible entry, preserving history and making the next prompt a child of that entry.
5. `/new` starts a new session while idle and resets the TUI transcript.
6. `/resume` opens the existing session selector through the slash command path.
7. `/name <value>` writes a session info entry and updates list/tree display.
8. `/compact` manually compacts the active branch while idle, appends a `compaction` entry, and updates future prompt context to include the summary plus recent kept messages.
9. Headless/RPC can expose equivalent control primitives for tests and future clients without depending on terminal UI.
10. Existing direct keybindings for model/session/auth selectors remain supported.

Unsupported slash commands should produce typed Rust errors or clear TUI status messages. They must not fall back to TypeScript.

## TypeScript Reference Boundary

Reference these TypeScript areas:

- `packages/coding-agent/src/core/session-manager.ts`: session entry shapes, append-only tree model, labels, branch creation, session naming, branch cloning, and build-session-context behavior.
- `packages/coding-agent/src/core/compaction/compaction.ts`: token estimation, cut point detection, previous-summary update, turn-prefix summaries, and compaction result shape.
- `packages/coding-agent/src/core/compaction/utils.ts`: conversation serialization and file-operation summary formatting.
- `packages/coding-agent/src/core/slash-commands.ts`: built-in command list and command naming.
- `packages/coding-agent/src/modes/interactive/interactive-mode.ts`: product semantics for `/tree`, `/fork`, `/compact`, `/new`, `/resume`, and `/name`.
- `packages/coding-agent/src/modes/interactive/components/tree-selector.ts`: tree selector product shape.

Carry forward now:

- Append-only session entries.
- Parent-id tree traversal.
- Label entries as metadata over target entries.
- Session info entries as append-only display name changes.
- Compaction entry shape: summary, first kept entry id, token count before compaction, optional details, optional hook-origin flag.
- Branch summary entry shape and LLM-context behavior.
- Token estimation using a deterministic local heuristic.
- Cut point rules that avoid cutting at tool results and preserve recent work.
- Manual compaction command behavior.
- Minimal built-in slash command registry.

Deliberately defer:

- Extension custom entry execution. Rust may parse and preserve `custom`/`custom_message` entries for compatibility, but it should not execute extension hooks or render custom extension components.
- Full autocomplete and command palette.
- HTML/share/import commands.
- Clipboard commands.
- Theme/settings editor commands.
- Automatic compaction policy integrated after every prompt.

## Architecture

### Session Data Model

Extend `pi-session` so Rust can open and append the core TypeScript session entries:

- `compaction`
- `branch_summary`
- `label`
- `custom`
- `custom_message`
- existing `message`, `model_change`, `thinking_level_change`, and `session_info`

`custom` and `custom_message` are compatibility entries in this phase. Rust should preserve their raw data when reading and rewriting active-branch clones, but it should not execute extension code. For LLM context, `custom_message` may be included only when it can be converted without images or extension renderer dependencies; otherwise it should be skipped with a typed unsupported-context diagnostic.

The session parser should not fail a whole session merely because it contains a known-but-unimplemented extension payload. It should fail on malformed JSONL, invalid headers, duplicate ids, cycles, or broken active paths.

The wire shape must remain TypeScript-compatible:

- `parentId`, not `parent_id`
- `firstKeptEntryId`
- `tokensBefore`
- `fromHook`
- `targetId`
- `customType`

### Session Tree APIs

Add tree-oriented APIs in `pi-session` or `pi-app-core`:

- Build a tree from all entries excluding the header.
- Resolve labels and latest label timestamp by target id.
- Return the active branch from any leaf.
- Return the current leaf id.
- Switch the current leaf to an existing entry while preserving the append-only file.
- Reset the leaf to create a new root.
- Append branch summary entries.
- Append label entries.
- Append session info entries.
- Create a new session from a selected branch path.

The implementation should avoid recursive traversal for deep trees. Large sessions should use iterative traversal and maps keyed by entry id.

### Active Context Semantics

Rust active context must match TypeScript session semantics for the supported entries:

- `message` entries contribute their AI message payload.
- `branch_summary` contributes a synthetic user/context message.
- `compaction` contributes a synthetic summary message before the kept messages.
- `model_change` updates current model metadata but does not become an LLM message.
- `thinking_level_change` updates current thinking level metadata but does not become an LLM message.
- `session_info`, `label`, and `custom` do not become LLM messages.
- `custom_message` is deferred unless it can be represented safely without extension behavior.

When a branch contains a compaction entry, context should include the compaction summary and entries from `firstKeptEntryId` forward on that active branch. Older messages summarized by compaction should not also be sent.

### Compaction Preparation

Add deterministic compaction preparation before any provider call:

- Read the active branch entries.
- If the leaf is already a compaction entry, report that compaction is unnecessary.
- Find the previous compaction entry if one exists.
- Use previous compaction summary as the prior summary for update-style summarization.
- Estimate tokens with a deterministic chars-over-4 heuristic plus special handling for tool calls/results and summaries.
- Compute `tokensBefore`.
- Choose a cut point that keeps approximately `keepRecentTokens`.
- Never cut at a tool result.
- If cutting inside a turn, detect the turn start and generate a separate turn-prefix summary.
- Extract file operations from tool calls/results where Rust can do so safely.

Default compaction settings for this phase:

- `enabled: true`
- `reserveTokens: 16384`
- `keepRecentTokens: 20000`

Read settings from `settings.json` if fields already exist or are added in a narrow `compaction` object. Do not implement a full settings editor.

### Compaction Execution

Manual compaction should:

1. Require the runtime to be idle.
2. Prepare compaction from the active branch.
3. Build a summarization prompt with serialized old conversation and optional previous summary.
4. Use the current configured live provider/model through Rust provider abstractions.
5. Support cancellation through the existing runtime abort pattern or a new compaction task controller.
6. Append a `compaction` entry only after summary generation succeeds.
7. Rebuild the idle runtime/session context after appending the compaction entry.
8. Update the TUI transcript with a compact status entry or reload from active session context.

If compaction fails, it must leave the session file, active leaf, runtime, transcript, and input intact.

Default tests should use a fake summarizer/provider, not OpenAI. A live smoke test may be ignored by default and gated by explicit environment variables.

### Slash Command Substrate

Add a minimal Rust slash command layer. It should parse only a whole prompt submitted by the user when the input starts with `/`.

Suggested command enum:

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

This phase should not implement slash autocomplete. It should provide deterministic parsing and useful error messages:

- Unknown command.
- Missing required argument.
- Command unavailable while running.
- Command unavailable for ephemeral sessions.
- Command needs live provider auth.

The command path should produce `AppCommand` or `TuiAction` outcomes rather than embedding terminal key checks. The parser itself can live outside TUI rendering so headless/RPC tests can reuse it.

### TUI Integration

TUI should add:

- Slash parsing on submit before treating input as a prompt.
- A tree selector overlay with rows for entry id, role/type, label, timestamp, and active-path marker.
- Idle-only command execution.
- Status messages for compaction progress and completion.
- Error messages that do not clear the prompt input unless the command succeeded.
- Runtime replacement only after successful session switch, new session, branch, or compaction.

Suggested behavior:

- `/tree` opens a selector.
- Confirming a tree selector entry switches the active leaf and reloads transcript from that branch.
- `/fork` opens the same tree selector in fork mode. Confirming an entry switches leaf to that entry; the next submitted prompt creates the new branch.
- `/new` creates a new session and clears transcript.
- `/resume` opens the existing session selector.
- `/name foo` appends session info and updates footer/session lists.
- `/compact` launches a non-blocking compaction task, similar to prompt runtime tasks, and prevents prompt submission until it finishes.

### Headless And RPC Integration

Add non-TUI surfaces where useful for deterministic tests and future clients:

- RPC command for `get_tree`.
- RPC command for `switch_leaf`.
- RPC command for `compact`.
- Headless flags can remain minimal. If added, prefer control operations such as `--session-tree`, `--compact-session`, and `--name-session` only if they do not bloat the CLI.

The plan may decide whether to expose all controls through RPC first and defer extra CLI flags. TUI should be the primary product surface in this phase.

### Error Handling

Use typed errors at crate boundaries:

- Unknown slash command.
- Invalid slash command arguments.
- Session entry not found.
- Session tree has duplicate ids.
- Session tree has missing parent.
- Session tree has a cycle.
- Compaction unnecessary.
- Compaction unavailable while running.
- Compaction requires persisted session.
- Compaction requires live provider auth.
- Summary generation failed.
- Runtime rebuild failed after successful session append.

Errors must not include provider secrets, raw auth values, or full serialized prompts.

### Security And Data Safety

- Do not log or render raw API keys.
- Do not rewrite full session files except when creating a new branched session file.
- Do not mutate or remove existing entries.
- Preserve unrelated branches when switching active leaf.
- Preserve labels when cloning or exporting active branches.
- Use same-directory temp write only when creating new files that require atomic creation.
- Default tests must not use real API keys, paid tokens, or external network calls.

### Performance Requirements

The session tree and compaction preparation must be fast enough for large coding sessions:

- Build a 10,000-entry tree under a small fixed budget.
- Filter/render a 10,000-entry tree selector under a small fixed budget.
- Prepare compaction for a 10,000-entry branch under a small fixed budget.
- Preserve existing TUI transcript render budgets.

The implementation should avoid recursive tree walking and repeated full-tree scans inside per-row rendering.

## Testing Requirements

Add tests at each layer:

### `pi-session`

- Parse TypeScript fixture containing `compaction`, `branch_summary`, `label`, `session_info`, and normal messages.
- Reject duplicate ids, cycles, and missing parents.
- Build tree with labels.
- Resolve active branch through branch summaries and compactions.
- Append compaction, branch summary, label, and session info entries.
- Clone active branch preserving labels.

### `pi-app-core`

- Build active prompt context with compaction summary plus kept messages.
- Prepare compaction with no previous compaction.
- Prepare compaction with previous compaction.
- Detect split-turn compaction.
- Skip/diagnose unsupported custom message payloads.
- Rebuild runtime after successful session switch or compaction.

### `pi-agent-runtime`

- Ensure prompt context uses compacted active messages.
- Ensure aborted compaction-like provider work does not poison the next prompt if a shared task controller is added.

### `pi-headless` / `pi-rpc`

- Serialize and deserialize tree commands.
- Switch leaf through RPC.
- Return typed errors for busy/unavailable commands.
- Compact with fake provider and append a compaction entry.

### `pi-tui`

- Slash parser tests for commands and errors.
- `/tree` opens tree selector and does not submit a prompt.
- `/fork` opens fork selector and next prompt branches from selected entry.
- `/new` clears transcript and replaces runtime while idle.
- `/name` appends session info and keeps input behavior correct.
- `/compact` starts non-blocking compaction, blocks concurrent prompt submission, appends summary, and restores runtime.
- Busy command attempts do not mutate input, transcript, session, settings, or runtime.
- Tree selector rendering handles narrow widths.
- Performance smoke tests for tree selector and compaction preparation.

## Verification

Required verification after implementation:

```bash
cargo fmt --all -- --check
cargo test -p pi-session
cargo test -p pi-app-core
cargo test -p pi-rpc
cargo test -p pi-headless
cargo test -p pi-tui
cargo test -p pi-tui --test perf -- --ignored --nocapture
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
npm run check
git diff --check
```

If tests create or modify TypeScript fixtures, run only the specific affected package tests requested by the implementation plan. Do not run `npm run dev`, `npm run build`, or `npm test`.

## Open Questions For Implementation Plan

These should be resolved conservatively in the plan without requiring another product decision unless implementation discovers a hard blocker:

1. Whether compaction should be exposed through extra headless flags now or only RPC/TUI.
   - Recommendation: RPC and TUI now; defer more CLI flags unless tests need them.
2. Whether `custom_message` should become LLM context.
   - Recommendation: include plain text only; skip images and structured extension details with a diagnostic.
3. Whether `/fork` should summarize abandoned branches in Phase 5E.
   - Recommendation: support branch summary data model, but make LLM-generated branch summaries optional and defer automatic summary prompts.
4. Whether automatic compaction should trigger after prompt completion.
   - Recommendation: no. Manual `/compact` only in Phase 5E, with an internal preparation API designed for future automatic use.

## Completion Criteria

Phase 5E is complete when:

- Rust can open TypeScript sessions containing the supported tree and compaction entries.
- Rust can build and render a tree selector for a branched session.
- Rust can switch active branches and rebuild prompt context without TypeScript.
- Rust can manually compact a long active branch with a fake provider in default tests.
- Rust appends TypeScript-compatible `compaction` entries.
- Rust TUI supports the agreed minimal slash commands.
- Existing headless, RPC, auth, model selector, prompt, and TUI performance tests still pass.
- No TypeScript production path is used or required.
