# Rust TUI Auth Provider Setup Refactor Spec

Status: Implementation contract; user review waived by request
Date: 2026-05-11
Phase: 5D

## Decision

Phase 5D should make the Rust TUI able to configure and use supported provider authentication without TypeScript. Phase 5C delivered responsive transcript rendering plus session/model selectors. The next large user-facing gap is provider readiness: a user can choose the supported provider, enter an API key, persist it, remove it, see why a model is or is not usable, and continue prompting through the Rust runtime.

The phase is intentionally API-key only and OpenAI only because the Rust provider registry currently exposes only OpenAI as a live provider. The implementation should still introduce clean provider/auth setup boundaries so Phase 6 can add more providers without rewriting the TUI flow.

TypeScript remains reference material only. Do not add a TypeScript fallback, Node bridge, shell-out bridge, compatibility wrapper, or degraded TS path.

## Planner And Reviewer Role

This document is intended for agentic implementers. The coordinator should act as planner and reviewer, not as the primary implementation worker.

Reviewer responsibilities:

- Keep implementation inside the Phase 5D boundary.
- Require tests before behavior changes.
- Reject any path that prints, logs, renders, serializes, or panics with a raw API key.
- Reject auth writes that can leave a partially written `auth.json`.
- Reject runtime/session/model changes while a prompt is running.
- Reject TypeScript runtime paths, provider expansion, OAuth, and full settings-editor work.
- Require key handling to remain action-based through `TuiAction` and `Keymap`.

## Current State

The Rust workspace currently has:

- `pi-app-config` reads `settings.json` and OpenAI API-key credentials from `auth.json`.
- `pi-auth-config` resolves `OPENAI_API_KEY` and `OPENAI_BASE_URL`, with environment variables taking precedence over the auth file.
- `pi-app-core` prepares shared prompt runtime state for headless and TUI paths.
- `pi-provider-registry` contains a static OpenAI provider descriptor and OpenAI client construction.
- `pi-model-resolver` lists static OpenAI models and validates requested capabilities.
- `pi-tui` has generic selector overlays, idle-only session/model runtime rebuild, non-blocking prompt execution, and high-performance transcript rendering.
- `pi-headless --config-check` reports auth source diagnostics without provider calls.

Known limitations:

- `auth.json` can be read but cannot be written, updated, or cleaned up by Rust code.
- `settings.json` can be read but cannot persist default provider/model from Rust code.
- The Rust TUI has no `/login` or `/logout` equivalent.
- The Rust TUI model selector lists supported models but does not show auth readiness.
- Missing auth usually appears only when runtime construction fails.
- Environment auth precedence is correct but not obvious after a user saves a key to `auth.json`.
- The TUI selector/input model can collect text, but there is no modal state for secret entry.

## Goals

- Add Rust-native auth file update/remove primitives for supported API-key credentials.
- Add Rust-native settings update primitives for default provider/model.
- Add core provider setup APIs that expose provider readiness, auth source, and default model selection without leaking secrets.
- Add TUI login/logout flows for OpenAI API-key auth.
- Mask API-key input in rendered UI.
- Keep auth changes idle-only and rebuild the runtime only when safe.
- Make the model selector auth-aware so unavailable models explain the login requirement instead of failing later.
- Preserve existing headless prompt, JSON/RPC, session, and TUI performance behavior.
- Keep all default tests local, deterministic, and token-free.

## Non-Goals

- No OAuth or subscription login flow.
- No browser opening, callback server, redirect paste, OAuth token refresh, or lock-coordinated OAuth refresh.
- No multi-provider implementation beyond data shapes required for clean OpenAI setup.
- No `packages/ai` model/provider matrix migration.
- No custom provider or extension runtime registration.
- No Bedrock setup dialog beyond static future guidance.
- No full settings editor.
- No TypeScript `Editor` parity.
- No real provider calls in tests.
- No TypeScript fallback or bridge.

## Product Boundary

Phase 5D should deliver a visible Rust TUI provider setup loop:

1. A user can open an auth/provider setup flow from a configurable keybinding.
2. A user can see OpenAI auth readiness without exposing secret values.
3. A user can enter an OpenAI API key and save it to `auth.json`.
4. A user can cancel secret entry without mutating auth, settings, input, transcript, or runtime state.
5. A user can remove the stored OpenAI API key with logout; environment variables remain untouched.
6. After saving auth, the TUI can select the default supported OpenAI model and persist default provider/model settings when idle.
7. The model selector only offers prompt-capable Rust-supported models and indicates when auth is missing.
8. If `OPENAI_API_KEY` is set, the TUI reports environment auth as selected even when `auth.json` also contains a stored key.

Unsupported operations should be absent or return typed Rust errors. They must not fall back to TypeScript.

## TypeScript Reference Boundary

`packages/coding-agent/src` is product reference material.

Carry forward now:

- `core/auth-storage.ts`: auth file shape, secret redaction, create parent directory, restrictive file permissions, merge provider entries on write, remove only stored credentials on logout.
- `core/auth-guidance.ts`: direct user guidance when no auth or no model is available.
- `modes/interactive/components/oauth-selector.ts`: provider selector shows configured/unconfigured/environment status.
- `modes/interactive/components/login-dialog.ts`: login is a focused modal that can prompt, cancel, and restore prior UI.
- `modes/interactive/interactive-mode.ts`: `/login` API-key save, `/logout` stored credential removal, refresh after auth changes, default model selection when the previous model is unknown.

Deliberately defer:

- OAuth providers, OAuth refresh, browser launch, callback-server redirect paste, and subscription auth warnings.
- Dynamic extension/custom provider registration.
- Full TS model registry availability rules for providers not yet implemented in Rust.
- Bedrock credential guidance beyond a later static provider help screen.
- Full settings and keybinding editors.

## Architecture

### Auth File Updates

Extend `pi-app-config` with write-safe auth storage operations rather than putting filesystem writes in the TUI.

Required behavior:

- Load the current `auth.json` if it exists; missing file starts from `{}`.
- Preserve unsupported provider entries and unknown fields when updating/removing OpenAI.
- Write `openai: { "type": "api_key", "key": "<secret>", "baseUrl": "<optional>" }` for saved OpenAI API-key auth.
- Remove only the stored `openai` credential on logout.
- Create the parent agent directory if needed.
- On Unix, create parent directory with mode `0700` when possible and write the auth file with mode `0600`.
- Write through a temporary file in the same directory and rename into place so callers never observe a partially written JSON file.
- Keep raw secret values out of error displays, debug output, and tests.

Cross-process lock parity with the TypeScript `proper-lockfile` implementation is deferred until OAuth refresh or concurrent credential mutation becomes a Rust requirement. Atomic replace plus merge-on-write is required now.

### Settings Updates

Extend `pi-app-config` with focused settings updates for Rust-supported defaults:

- Set or clear `defaultProvider`.
- Set or clear `defaultModel`.
- Preserve unrelated settings keys and unknown fields.
- Use the same safe-write helper as auth updates.

This is not a full settings editor. Phase 5D should only write provider/model defaults needed by auth setup and confirmed model selection.

### Core Provider Setup

Add a reusable `pi-app-core` provider setup layer consumed by TUI and future headless diagnostics.

Suggested responsibilities:

- Produce `ProviderSetupRow` values for Rust-supported API-key providers.
- Report provider id, display name, auth kind, configured status, selected auth source, stored-auth presence, env-auth presence, default model id, and prompt-capable model count.
- Save an API key for a supported provider.
- Logout stored credentials for a supported provider.
- Persist default provider/model after successful setup.
- Rebuild an idle runtime after auth or default model changes.

Only OpenAI should be supported in Phase 5D. Unsupported provider ids should produce typed errors.

### TUI Auth Setup UI

Build on the existing selector and input infrastructure.

Suggested state:

```rust
pub enum AuthSetupMode {
    ProviderSelector,
    ApiKeyEntry { provider_id: String, provider_name: String },
    LogoutSelector,
}
```

Exact shapes may differ, but the TUI must represent auth setup separately from session/model selectors. API key entry must not write into the normal prompt input buffer.

Required behavior:

- Add configurable actions for opening login and logout flows.
- Open login provider selector only while idle.
- Show provider rows with auth source labels such as `configured`, `env: OPENAI_API_KEY`, or `unconfigured`.
- Confirm OpenAI API-key login to open a masked secret entry modal.
- Save non-empty API keys only.
- Cancel from provider selector or secret entry without mutation.
- Logout removes only stored `auth.json` credentials.
- If environment auth is active, logout should report that stored auth was removed or absent and environment auth still wins.
- After successful login, select and persist the default Rust-supported OpenAI prompt model if no active usable model is configured.
- If auth is saved but no default model is available, display typed guidance that the user should use the model selector.

Default model selection after login is deterministic:

1. If `settings.defaultModel` is set and resolves to a prompt-capable OpenAI model, keep it.
2. Otherwise select the Rust built-in OpenAI setup default `gpt-5`.
3. If `gpt-5` is absent from the Rust model catalog or is not prompt-capable, return typed guidance instead of choosing another model silently.

Do not use the TypeScript `defaultModelPerProvider` value for this phase; the Rust catalog is the source of truth.

### Model Selector Readiness

The model selector should reuse core readiness metadata:

- Prompt-capable models remain the only selectable models.
- Models requiring missing auth should either be hidden with a clear empty-state guidance or displayed as unavailable rows that cannot be confirmed.
- Confirming a model persists `defaultProvider` and `defaultModel` in settings when it succeeds.
- Runtime mutation remains idle-only.

For Phase 5D, hiding unavailable OpenAI models when no OpenAI auth source exists is acceptable if the empty state points to login.

## Input And Keymap

Extend `TuiAction` rather than hardcoding terminal keys.

Suggested new actions:

- `OpenLogin`
- `OpenLogout`
- `AuthSubmit`
- `AuthCancel`
- `AuthDeleteBackward`

Default keys should live in the keymap defaults. Suggested defaults:

- Open login: `ctrl+l`
- Open logout: `ctrl+shift+l` or another non-conflicting configurable binding supported by current key ids.
- Secret entry submit/cancel/delete: reuse `enter`, `escape`, `backspace` in auth-entry mode.

If current key id support cannot express `ctrl+shift+l` clearly, choose a supported non-conflicting default and document it in tests. Do not hardcode checks in app or event-loop logic.

## Error Handling

Use typed errors at crate boundaries:

- Missing auth is user guidance, not a panic.
- Empty API key is a validation error that keeps the modal open or reports a typed error without writing.
- Auth file parse/write failures keep current runtime and app state.
- Settings write failures keep current runtime and app state.
- Runtime rebuild failures after auth save keep the saved auth but report that model selection/runtime rebuild failed.
- Busy prompt errors must not clear input, close auth modals, mutate settings, mutate auth files, or replace runtime.
- Unsupported provider errors must name the provider id but never include secret values.

## Security Requirements

- Raw API keys must not appear in `Debug`, `Display`, rendered UI, transcript entries, panic messages, test snapshots, JSON diagnostics, or final status strings.
- Rendered API-key entry should show a fixed mask or bullet-equivalent ASCII mask; do not show the entered key.
- Auth file writes must be deterministic JSON and preserve unrelated entries.
- Auth file permissions should be restrictive on Unix. On non-Unix platforms, best-effort safe writes are acceptable.
- Tests should include a sentinel secret and assert it is not present in formatted errors, app transcript, rendered buffers, or diagnostics output.

## Performance Requirements

Auth setup is not a high-throughput path, but it must not regress Phase 5C user-facing performance:

- Opening login/logout selectors should be proportional to the number of supported Rust providers.
- Rendering auth modals should not traverse the transcript or rebuild model/session lists.
- Existing Phase 5C perf tests must continue passing.

## Testing Strategy

Default tests remain Cargo-only and token-free.

Required unit tests:

- Auth file save creates parent directory/file and reloads the saved OpenAI API key.
- Auth file save preserves unrelated provider entries.
- Auth file logout removes only stored OpenAI credentials.
- Auth file writes do not leak raw keys through error/debug display.
- Settings update persists default provider/model and preserves unrelated keys.
- Core provider setup reports environment auth as selected before stored auth.
- Core provider setup reports stored auth when env is absent.
- Core provider setup rejects unsupported providers with a typed error.
- TUI login provider selector opens only while idle.
- TUI API-key entry masks rendered input.
- TUI login cancel leaves auth/settings/runtime/input/transcript unchanged.
- TUI login confirm writes auth, persists defaults, and rebuilds idle runtime.
- TUI logout removes stored auth and leaves env auth status intact.
- Model selector with missing auth shows login guidance or no selectable unavailable rows.
- Busy prompt blocks login/logout/model auth mutations without closing current UI state.

Required integration tests:

- `pi-tui` event-loop test for login save followed by a mock-free runtime rebuild using local temp config and no provider call.
- `pi-tui` render test proving the sentinel secret is absent from the frame buffer.
- `pi-app-core` provider setup test covering save, reload, default model persistence, and readiness status.

Required verification after implementation:

```bash
cargo fmt --all -- --check
cargo test -p pi-app-config
cargo test -p pi-app-core
cargo test -p pi-tui
cargo test -p pi-tui --test perf -- --ignored --nocapture
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
npm run check
git diff --check
```

Do not run `npm run dev`, `npm run build`, or `npm test`.

## Acceptance Criteria

- Rust can save and remove OpenAI API-key auth without TypeScript.
- Rust can persist default provider/model settings for successful model setup.
- Rust TUI exposes login and logout flows through configurable actions.
- Rust TUI masks API-key entry and never renders raw secrets.
- Rust TUI model selection is auth-aware and gives login guidance when auth is missing.
- Runtime replacement remains idle-only.
- Existing prompt streaming, abort behavior, session/model selectors, transcript scrollback, and perf budgets remain intact.
- No TypeScript production path is introduced.
- Cargo fmt, targeted crate tests, workspace tests, clippy, perf smoke, and `git diff --check` pass.

## Later Phases

- Phase 5E: Rust prompt editor parity with the TypeScript `Editor`.
- Phase 5F: markdown rendering and richer message presentation.
- Phase 5G: settings/keybinding editor.
- Phase 6: migrate more `packages/ai` providers and model generation into Rust.
- Phase 7: Rust extension/plugin and skill runtime.
- Phase 8: delete or archive superseded TypeScript runtime packages.

## Open Questions

- None for Phase 5D. OAuth, multi-provider setup, and settings editor work are explicitly deferred.
