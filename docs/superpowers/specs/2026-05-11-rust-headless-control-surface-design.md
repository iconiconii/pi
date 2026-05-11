# Rust Headless Control Surface Refactor Spec

Status: Implementation contract for Phase 4
Date: 2026-05-11

## Decision

Phase 4 continues the complete Rust rewrite by making the Phase 3 headless prompt path operationally usable without TypeScript. TypeScript remains reference material only. There is no TS production fallback, compatibility wrapper, bridge, or degraded TS path.

The work is split into independently shippable slices:

- Phase 4A: CLI control operation routing plus Rust model catalog/listing.
- Phase 4B: Rust config/auth diagnostics.
- Phase 4C: Rust session list/show/export.
- Phase 4D: enriched Rust RPC state for the future TUI.

Phase 4A is the first implementation target. Later slices must build on the same control-operation and output conventions.

## Design Principles

- Rust owns the migrated behavior.
- Original TS paths define product intent, not runtime compatibility.
- Prefer explicit Rust data models over stringly typed output.
- Keep control operations local and token-free.
- Keep `pi-cli` thin; reusable logic belongs in crates consumed by the future Rust TUI.
- Keep OpenAI as the only live provider required in this phase.
- Do not run or require `npm run check` on this branch.

## Phase Boundary

Phase 4 is a headless control-surface phase, not a full `packages/ai` or `packages/tui` migration phase. It should make the Rust CLI useful enough to inspect models, diagnose local config, inspect/export Rust sessions, and expose a stronger RPC state boundary for the next Rust TUI phase.

The following are deliberately deferred:

- Dynamic provider/model discovery.
- Multi-provider parity with the TypeScript `packages/ai` matrix.
- Interactive terminal UI behavior from `packages/tui`.
- HTML export and old TS-only session entry compatibility.
- OAuth login and custom provider/plugin runtimes.

## Output Conventions

Control operations use the existing global `--mode` flag:

- `--mode text` is the default and writes human-readable output.
- `--mode json` writes one structured JSON value to stdout.
- `--mode rpc` is invalid for CLI control operations.

No new `--json` flag is added.

`--print` is prompt-specific and is invalid with control operations. `--stdin` is prompt-specific and is invalid with control operations.

For `--export-session`, `--export-format text|json` selects the exported session payload format. In `--mode json`, metadata and payload are returned in one JSON object. In `--mode text`, text exports print the raw text export and JSON exports print the raw JSON export.

Control operation JSON output is a single JSON value followed by a newline, not the prompt-mode JSONL event stream.

Validation matrix:

| Operation | Needs prompt | Needs auth | Loads settings | Allows `--mode json` | Allows `--mode rpc` | Allows `--stdin`/`--print` |
| --- | --- | --- | --- | --- | --- | --- |
| `--list-models [search]` | No | No | No | Yes | No | No |
| `--config-check` | No | No | Yes | Yes | No | No |
| `--list-sessions` | No | No | Yes | Yes | No | No |
| `--show-session <path-or-id>` | No | No | Yes | Yes | No | No |
| `--export-session <path-or-id>` | No | No | Yes | Yes | No | No |

## Intentional Differences From TypeScript

These differences are deliberate and must be tested or documented in implementation notes:

- TS `--export` writes HTML through `packages/coding-agent/src/core/export-html/index.ts`; Rust Phase 4 uses `--export-session` and exports text or JSON only. HTML export is a later phase.
- TS `--list-models [search]` uses fuzzy filtering. Rust Phase 4A supports optional search but may use deterministic case-insensitive provider/model/display substring matching first. Fuzzy ranking can be added later if needed.
- TS `AuthStorage.getApiKey()` priority is runtime override, auth file, OAuth, environment, fallback. Rust Phase 3 already uses environment before auth file for OpenAI auth. Phase 4 keeps the Rust live-path precedence: `OPENAI_API_KEY` wins over `auth.json`, and `OPENAI_BASE_URL` wins over auth-file base URL. `--config-check` must report all detected sources and the selected source.
- TS sessions keep an in-memory leaf pointer while a session is open. Closed-session export without an explicit leaf falls back to the last entry. Rust Phase 4 uses the current Rust JSONL rule: active branch is the parent chain from the last entry in the file.
- TS supports many session entry variants. Rust Phase 4 operates on Rust-supported session entries only and does not promise compatibility with old TS-only entries.
- TS custom `models.json` providers are not migrated in Phase 4. Rust Phase 4 uses static Rust built-ins only.

## Execution Slices

### Phase 4A: Model Listing Control Surface

Original TypeScript paths:

- `packages/coding-agent/src/cli/args.ts`
- `packages/coding-agent/src/cli/list-models.ts`
- `packages/coding-agent/src/core/model-registry.ts`
- `packages/coding-agent/src/core/model-resolver.ts`
- `packages/coding-agent/src/core/provider-display-names.ts`
- `packages/ai/src/models.ts`
- `packages/ai/src/models.generated.ts`
- `packages/ai/src/providers/register-builtins.ts`
- `packages/ai/src/types.ts`

Rust targets:

- `crates/pi-headless/src/args.rs`
- `crates/pi-headless/src/lib.rs`
- `crates/pi-headless/src/model_output.rs`
- `crates/pi-ai-types/src/model.rs`
- `crates/pi-model-resolver/src/resolver.rs`
- `crates/pi-provider-registry/src/registry.rs`
- `crates/pi-cli/src/main.rs`

Required behavior:

- Add `--list-models [search]`.
- Do not require prompt text for `--list-models`.
- Reject `--list-models` with `--stdin`, `--print`, or `--mode rpc`.
- Text output lists deterministic provider/model rows.
- JSON output is a single object:

```json
{
  "type": "model_list",
  "models": [
    {
      "providerId": "openai",
      "providerDisplayName": "OpenAI",
      "modelId": "gpt-5",
      "displayName": "GPT-5",
      "capabilities": {
        "tools": true,
        "vision": true,
        "thinking": "high",
        "jsonOutput": true
      },
      "source": "builtin"
    }
  ]
}
```

Acceptance:

- `pi --list-models` works without auth.
- `pi --mode json --list-models` works without auth.
- `pi --list-models gpt-5` filters deterministically.
- Existing prompt text/json/rpc behavior remains unchanged.

### Phase 4B: Config/Auth Diagnostics

Original TypeScript paths:

- `packages/coding-agent/src/config.ts`
- `packages/coding-agent/src/core/settings-manager.ts`
- `packages/coding-agent/src/core/auth-storage.ts`
- `packages/coding-agent/src/core/resolve-config-value.ts`
- `packages/coding-agent/src/core/auth-guidance.ts`
- `packages/ai/src/env-api-keys.ts`

Rust targets:

- `crates/pi-app-config/src/paths.rs`
- `crates/pi-app-config/src/settings.rs`
- `crates/pi-app-config/src/auth_file.rs`
- `crates/pi-auth-config/src/env.rs`
- `crates/pi-headless/src/config_check.rs`
- `crates/pi-headless/src/lib.rs`

Required behavior:

- Add `--config-check`.
- Load agent dir, settings path, auth path, session dir, cwd, selected provider, selected model, and OpenAI auth/base-url sources.
- Do not call provider APIs.
- Do not print secret values in text, JSON, debug, or errors.
- Report both detected source and selected source for auth and base URL.

JSON output shape:

```json
{
  "type": "config_check",
  "agentDir": "/home/user/.pi/agent",
  "settingsPath": "/home/user/.pi/agent/settings.json",
  "authPath": "/home/user/.pi/agent/auth.json",
  "sessionDir": "/home/user/.pi/agent/sessions/--cwd--",
  "cwd": "/repo",
  "provider": "openai",
  "model": "gpt-5",
  "openaiAuth": {
    "present": true,
    "selectedSource": "environment",
    "detectedSources": ["environment", "auth_file"]
  },
  "openaiBaseUrl": {
    "status": "present",
    "selectedSource": "environment"
  }
}
```

Acceptance:

- Missing auth is diagnostic output, not a crash.
- Invalid base URL is reported without leaking secret material.
- `OPENAI_API_KEY` is selected before auth-file key to match the current Rust live path.

### Phase 4C: Session Control

Original TypeScript paths:

- `packages/coding-agent/src/core/session-manager.ts`
- `packages/coding-agent/src/core/session-cwd.ts`
- `packages/coding-agent/src/core/export-html/index.ts`
- `packages/coding-agent/src/modes/rpc/rpc-types.ts`

Rust targets:

- `crates/pi-session/src/types.rs`
- `crates/pi-session/src/store.rs`
- `crates/pi-session/src/tree.rs`
- `crates/pi-session/src/lib.rs`
- `crates/pi-headless/src/session_control.rs`
- `crates/pi-headless/src/lib.rs`

Required behavior:

- Add `--list-sessions`.
- Add `--show-session <path-or-id>`.
- Add `--export-session <path-or-id>`.
- Add `--export-format text|json`, defaulting to `text`.
- Resolve sessions by path, exact id, or unambiguous partial id.
- Reject ambiguous partial ids.
- Sort session listing by file modified time descending.
- Active branch is the parent chain from the last non-header entry.
- Text export is deterministic:

```text
# Session <id>

## user
...

## assistant
...
```

JSON output shapes:

```json
{
  "type": "session_list",
  "sessions": [
    {
      "id": "session-id",
      "path": "/path/session.jsonl",
      "cwd": "/repo",
      "createdAt": "2026-05-11T00:00:00Z",
      "modifiedAt": 1778457900000,
      "messageCount": 2,
      "name": null
    }
  ]
}
```

`createdAt` is the timestamp stored in the Rust session header. `modifiedAt` is filesystem modified time encoded as Unix epoch milliseconds so the Rust implementation does not need an additional time-formatting dependency.

Text export wrapped in JSON mode:

```json
{
  "type": "session_export",
  "format": "text",
  "session": {
    "id": "session-id",
    "path": "/path/session.jsonl"
  },
  "content": "# Session session-id\n\n## user\n..."
}
```

Entry-preserving JSON export:

```json
{
  "type": "session_export",
  "format": "json",
  "session": {
    "id": "session-id",
    "path": "/path/session.jsonl"
  },
  "entries": []
}
```

Acceptance:

- Session operations work over Rust JSONL sessions.
- JSON export preserves complete supported Rust session entries.
- Text export includes active branch user/assistant messages.
- HTML export remains out of scope.

### Phase 4D: RPC State Enrichment

Original TypeScript paths:

- `packages/coding-agent/src/modes/rpc/rpc-types.ts`
- `packages/coding-agent/src/modes/rpc/rpc-mode.ts`
- `packages/coding-agent/src/modes/rpc/jsonl.ts`
- `packages/coding-agent/src/modes/rpc/rpc-client.ts`
- `packages/coding-agent/src/modes/interactive/interactive-mode.ts`
- `packages/coding-agent/src/modes/interactive/components/model-selector.ts`
- `packages/coding-agent/src/modes/interactive/components/session-selector.ts`
- `packages/tui/src/**`

Rust targets:

- `crates/pi-rpc/src/types.rs`
- `crates/pi-rpc/src/handler.rs`
- `crates/pi-headless/src/rpc_loop.rs`
- `crates/pi-headless/src/lib.rs`

Required behavior:

- Keep Phase 3 RPC prompt, abort, and shutdown behavior.
- Enrich `get_state` with optional TUI-oriented fields:
  - `protocolVersion`
  - `sessionPath`
  - `cwd`
  - `providerId`
  - `modelId`
  - `toolNames`
  - `activePrompt`
  - `messageCount`
- RPC remains internal v0 with no external compatibility promise.
- Phase 4 keeps the current RPC concurrency rule: while a prompt is actively running, `abort` and `shutdown` are handled immediately, but `prompt` and `get_state` receive a structured `busy` error. `activePrompt` is still included in normal state responses as a foundation for Phase 5, but live polling during an active prompt is a Phase 5 design decision.

Acceptance:

- `get_state` returns enough state for Phase 5 TUI foundation.
- Existing RPC smoke tests still pass.

## Performance Expectations

- Model listing is static, deterministic, and does not perform filesystem, network, or auth work.
- Config diagnostics may read settings/auth files and environment variables, but must never call a provider API.
- Session listing is allowed to be `O(number_of_session_files + supported_entries_read)` in Phase 4. A metadata index is out of scope until large-session performance becomes a real TUI bottleneck.
- Session export reads one selected JSONL file and walks the active branch once.
- RPC `get_state` may compute message count from the active branch in Phase 4. Phase 5 can cache derived state if TUI polling makes this hot.

## Non-Goals

- No interactive Rust TUI implementation.
- No migration of `packages/tui` implementation.
- No full provider matrix migration.
- No custom provider loader.
- No extension/plugin runtime.
- No skill execution runtime.
- No OAuth login flow.
- No HTML export.
- No remote model discovery.
- No TypeScript wrapper, bridge, fallback, or compatibility layer.
- No requirement that `npm run check` passes.

## Required Verification

Each slice must pass its targeted tests. The full phase is complete only after:

```bash
cargo fmt --all -- --check
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

Do not run `npm run check` for this phase.

## Later Phases

- Phase 5: Rust TUI foundation over the enriched RPC/runtime/session boundary.
- Phase 6: migrate more `packages/ai` providers and model generation into Rust to eliminate catalog drift.
- Phase 7: Rust extension/plugin and skill runtime.
- Phase 8: remove or archive superseded TypeScript runtime packages.
