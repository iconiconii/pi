# Rust Headless Control Surface Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans or superpowers:subagent-driven-development to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Reimplement the TypeScript headless control surfaces in Rust through independently verifiable slices: model listing, config/auth diagnostics, session inspection/export, and enriched RPC state.

**Architecture:** `pi-cli` remains a thin binary. CLI control operations are parsed in `pi-headless`, routed before prompt loading, and implemented using reusable APIs in `pi-model-resolver`, `pi-provider-registry`, `pi-app-config`, `pi-auth-config`, `pi-session`, and `pi-rpc`. TypeScript files are source references only.

**Tech Stack:** Rust 2024, Cargo workspace, `clap`, `serde`, `serde_json`, `thiserror`, existing Phase 3 crates.

---

## Source Mapping Rule

Each task names the original TypeScript paths that define the behavior being migrated. Read those files before implementing the task, but do not call into TypeScript or preserve a TS runtime path.

## Scope Decisions

- Implement Phase 4A first: `--list-models [search]`.
- Then implement 4B, 4C, and 4D in order.
- Use existing `--mode text|json` for control operation output.
- Reject `--mode rpc`, `--stdin`, and `--print` with control operations.
- Do not add a TypeScript fallback or wrapper.
- Do not run `npm run check`.
- Do not modify `packages/ai/src/models.generated.ts`.
- Do not commit unless the user asks.

## Contract Clarifications

- Control operation JSON output is one JSON object followed by a newline.
- Control operations never use prompt-mode JSONL event envelopes.
- `--mode json --export-session <id> --export-format text` returns `{ "type": "session_export", "format": "text", "session": ..., "content": "..." }`.
- `--mode json --export-session <id> --export-format json` returns `{ "type": "session_export", "format": "json", "session": ..., "entries": [...] }`.
- Session `modifiedAt` is Unix epoch milliseconds, not an RFC3339 string.
- During an active RPC prompt, Phase 4 keeps `get_state` as `busy`; live active-prompt state polling is deferred to Phase 5.

## Intentional Differences To Preserve

- Rust Phase 4 exports sessions as text or JSON, not HTML.
- Rust Phase 4A may use case-insensitive substring model search instead of TS fuzzy ranking.
- Rust OpenAI auth precedence remains environment before auth file to match the Phase 3 Rust live path.
- Rust session export uses the last-entry active branch rule already implemented in `pi-session`.
- Rust Phase 4 handles Rust-supported session entries only.

---

## Phase 4A File Structure

Create:

- `crates/pi-headless/src/model_output.rs`
- `crates/pi-headless/tests/model_output.rs`

Modify:

- `crates/pi-headless/src/args.rs`
- `crates/pi-headless/src/lib.rs`
- `crates/pi-headless/src/error.rs`
- `crates/pi-headless/tests/args.rs`
- `crates/pi-cli/tests/smoke.rs`
- `crates/pi-ai-types/src/model.rs`
- `crates/pi-model-resolver/src/resolver.rs`
- `crates/pi-model-resolver/tests/resolver.rs`
- `crates/pi-provider-registry/src/registry.rs`
- `crates/pi-provider-registry/tests/registry.rs`

### Task 0: Verify Source Behavior For 4A

**Source TypeScript:**

- `packages/coding-agent/src/cli/args.ts`
- `packages/coding-agent/src/cli/list-models.ts`
- `packages/coding-agent/src/core/model-registry.ts`
- `packages/coding-agent/src/core/model-resolver.ts`
- `packages/coding-agent/src/core/provider-display-names.ts`
- `packages/ai/src/models.ts`
- `packages/ai/src/models.generated.ts`
- `packages/ai/src/providers/register-builtins.ts`
- `packages/ai/src/types.ts`

**Rust targets:** Documentation note only.

- [ ] Read the source files above.
- [ ] Confirm TS `--list-models` supports optional search.
- [ ] Confirm TS list output sorts by provider then model id.
- [ ] Confirm Rust Phase 4A intentionally does not require auth for model listing.
- [ ] Confirm no TS runtime dependency will be introduced.

### Task 1: Add List-Models Control Args

**Source TypeScript:**

- `packages/coding-agent/src/cli/args.ts`

**Files:**

- Modify: `crates/pi-headless/src/args.rs`
- Modify: `crates/pi-headless/tests/args.rs`

- [ ] Update the test import in `crates/pi-headless/tests/args.rs`:

```rust
use pi_headless::{Cli, ControlOperation, Mode, ProviderArg, ValidationError};
```

- [ ] Add failing parse tests in `crates/pi-headless/tests/args.rs`:

```rust
#[test]
fn parses_list_models_without_search() {
    let cli = Cli::parse_from(["pi", "--list-models"]);
    assert_eq!(cli.control_operation(), Some(ControlOperation::ListModels { search: None }));
}

#[test]
fn parses_list_models_with_search() {
    let cli = Cli::parse_from(["pi", "--list-models", "gpt-5"]);
    assert_eq!(
        cli.control_operation(),
        Some(ControlOperation::ListModels { search: Some("gpt-5".to_owned()) })
    );
}
```

- [ ] Add failing validation tests:

```rust
#[test]
fn validation_accepts_list_models_without_prompt() {
    let cli = Cli::parse_from(["pi", "--list-models"]);
    assert_eq!(cli.validate(), Ok(()));
}

#[test]
fn validation_rejects_list_models_with_stdin() {
    let cli = Cli::parse_from(["pi", "--list-models", "--stdin"]);
    assert_eq!(cli.validate().unwrap_err(), ValidationError::ControlOperationStdinConflict);
}

#[test]
fn validation_rejects_list_models_with_print() {
    let cli = Cli::parse_from(["pi", "--list-models", "--print"]);
    assert_eq!(cli.validate().unwrap_err(), ValidationError::ControlOperationPrintConflict);
}

#[test]
fn validation_rejects_list_models_with_rpc_mode() {
    let cli = Cli::parse_from(["pi", "--mode", "rpc", "--list-models"]);
    assert_eq!(cli.validate().unwrap_err(), ValidationError::ControlOperationRpcConflict);
}
```

- [ ] Run:

```bash
cargo test -p pi-headless --test args
```

Expected: FAIL because `ControlOperation` and `--list-models` do not exist.

- [ ] Implement in `crates/pi-headless/src/args.rs`:

```rust
#[arg(long = "list-models", num_args = 0..=1, value_name = "SEARCH")]
pub list_models: Option<Option<String>>,

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ControlOperation {
    ListModels { search: Option<String> },
}

pub fn control_operation(&self) -> Option<ControlOperation> {
    self.list_models
        .as_ref()
        .map(|search| ControlOperation::ListModels { search: search.clone() })
}
```

- [ ] Add validation errors:
  - `ControlOperationStdinConflict`
  - `ControlOperationPrintConflict`
  - `ControlOperationRpcConflict`

- [ ] Change missing prompt validation so control operations do not require prompt text.

- [ ] Re-run:

```bash
cargo test -p pi-headless --test args
```

Expected: PASS.

### Task 2: Add Provider And Model Catalog APIs

**Source TypeScript:**

- `packages/coding-agent/src/core/model-registry.ts`
- `packages/coding-agent/src/core/model-resolver.ts`
- `packages/coding-agent/src/core/provider-display-names.ts`
- `packages/ai/src/models.ts`
- `packages/ai/src/models.generated.ts`
- `packages/ai/src/providers/register-builtins.ts`
- `packages/ai/src/types.ts`

**Files:**

- Modify: `crates/pi-ai-types/src/model.rs`
- Modify: `crates/pi-provider-registry/src/registry.rs`
- Modify: `crates/pi-provider-registry/tests/registry.rs`
- Modify: `crates/pi-model-resolver/src/resolver.rs`
- Modify: `crates/pi-model-resolver/tests/resolver.rs`

- [ ] Add failing provider registry tests:

```rust
#[test]
fn builtin_providers_are_listed_in_stable_order() {
    let registry = ProviderRegistry::builtin();
    let providers = registry.providers();
    assert_eq!(providers.len(), 1);
    assert_eq!(providers[0].id.0, "openai");
    assert_eq!(providers[0].display_name, "OpenAI");
}
```

- [ ] Add failing resolver tests:

```rust
#[test]
fn builtin_models_are_listed_in_stable_order() {
    let resolver = ModelResolver::new(ProviderRegistry::builtin());
    let models = resolver.list_models();
    let ids = models.iter().map(|entry| entry.model.id.as_str()).collect::<Vec<_>>();
    assert_eq!(ids, vec!["gpt-5", "gpt-5-mini", "gpt-5-nano", "text-embedding-3-small"]);
}

#[test]
fn listed_model_capabilities_match_resolve() {
    let resolver = ModelResolver::new(ProviderRegistry::builtin());
    for entry in resolver.list_models() {
        let resolved = resolver.resolve_model(entry.model.clone()).unwrap();
        assert_eq!(entry.capabilities, resolved.capabilities);
    }
}
```

- [ ] Run:

```bash
cargo test -p pi-provider-registry --test registry
cargo test -p pi-model-resolver --test resolver
```

Expected: FAIL because list APIs and display names do not exist.

- [ ] Add `display_name: String` to `ProviderDescriptor`.
- [ ] Add `ProviderRegistry::providers() -> Vec<ProviderDescriptor>` sorted by provider id.
- [ ] Add catalog types in `crates/pi-model-resolver/src/resolver.rs` or a focused module if the file becomes crowded. Keep these as domain structs; JSON shaping belongs in `pi-headless`:

```rust
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelCatalogEntry {
    pub model: ModelId,
    pub display_name: String,
    pub capabilities: ModelCapabilities,
    pub source: ModelCatalogSource,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelCatalogSource {
    Builtin,
}

impl ModelCatalogSource {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Builtin => "builtin",
        }
    }
}
```

- [ ] Add `ModelResolver::list_models() -> Vec<ModelCatalogEntry>`.
- [ ] Keep model data static in Rust.
- [ ] Re-run targeted tests.

Expected: PASS.

### Task 3: Add Model List Output Writers

**Source TypeScript:**

- `packages/coding-agent/src/cli/list-models.ts`

**Files:**

- Create: `crates/pi-headless/src/model_output.rs`
- Create: `crates/pi-headless/tests/model_output.rs`
- Modify: `crates/pi-headless/src/lib.rs`

- [ ] Add a local writer helper in `crates/pi-headless/tests/model_output.rs`:

```rust
#[derive(Default)]
struct VecHeadlessWriter {
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

impl HeadlessWriter for VecHeadlessWriter {
    fn stdout(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        self.stdout.extend_from_slice(bytes);
        Ok(())
    }

    fn stderr(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        self.stderr.extend_from_slice(bytes);
        Ok(())
    }
}
```

- [ ] Add failing text output tests:

```rust
#[test]
fn text_model_list_contains_provider_model_and_capabilities() {
    let models = fixture_models();
    let mut writer = VecHeadlessWriter::default();
    write_model_list_text(&mut writer, &models, None).unwrap();
    let stdout = String::from_utf8(writer.stdout).unwrap();
    assert!(stdout.contains("openai"));
    assert!(stdout.contains("gpt-5"));
    assert!(stdout.contains("tools"));
}
```

- [ ] Add failing JSON output tests:

```rust
#[test]
fn json_model_list_is_single_json_object() {
    let models = fixture_models();
    let mut writer = VecHeadlessWriter::default();
    write_model_list_json(&mut writer, &models, None).unwrap();
    let value: serde_json::Value = serde_json::from_slice(&writer.stdout).unwrap();
    assert_eq!(value["type"], "model_list");
    assert_eq!(value["models"][0]["providerId"], "openai");
}
```

- [ ] Add failing search test:

```rust
#[test]
fn model_list_search_filters_by_provider_model_or_display_name() {
    let models = fixture_models();
    let filtered = filter_models(&models, Some("nano"));
    assert_eq!(filtered.len(), 1);
    assert_eq!(filtered[0].model.id, "gpt-5-nano");
}
```

- [ ] Run:

```bash
cargo test -p pi-headless --test model_output
```

Expected: FAIL because `model_output.rs` does not exist.

- [ ] Implement:

```rust
pub fn filter_models<'a>(
    models: &'a [ModelCatalogEntry],
    search: Option<&str>,
) -> Vec<&'a ModelCatalogEntry>;

pub fn write_model_list_text(
    writer: &mut impl HeadlessWriter,
    models: &[ModelCatalogEntry],
    search: Option<&str>,
) -> Result<(), HeadlessError>;

pub fn write_model_list_json(
    writer: &mut impl HeadlessWriter,
    models: &[ModelCatalogEntry],
    search: Option<&str>,
) -> Result<(), HeadlessError>;
```

- [ ] `filter_models` must be case-insensitive and deterministic.
- [ ] JSON output must be one JSON object with trailing newline.
- [ ] Text output must be stable enough for smoke tests, but does not need TS table styling.
- [ ] Re-run targeted test.

Expected: PASS.

### Task 4: Route `--list-models` Through `pi-headless`

**Source TypeScript:**

- `packages/coding-agent/src/cli.ts`
- `packages/coding-agent/src/cli/list-models.ts`

**Files:**

- Modify: `crates/pi-headless/src/lib.rs`
- Modify: `crates/pi-cli/tests/smoke.rs`

- [ ] Add failing CLI smoke tests:

```rust
#[test]
fn list_models_text_does_not_require_auth_or_prompt() {
    let output = pi(["--list-models"]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert!(stdout(&output).contains("gpt-5"));
    assert_eq!(stderr(&output), "");
}

#[test]
fn list_models_json_does_not_require_auth_or_prompt() {
    let output = pi(["--mode", "json", "--list-models"]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    let value: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(value["type"], "model_list");
}
```

- [ ] Run:

```bash
cargo test -p pi-cli --test smoke list_models
```

Expected: FAIL because `--list-models` is not routed.

- [ ] Add `pub mod model_output;` to `crates/pi-headless/src/lib.rs`.
- [ ] In `run(cli)`, route `cli.control_operation()` before `RunConfig::load(&cli)?` if the operation does not need config.
- [ ] For `ListModels`, construct `ProviderRegistry::builtin()` and `ModelResolver`.
- [ ] Write text output for `Mode::Text`.
- [ ] Write JSON output for `Mode::Json`.
- [ ] Reject `Mode::Rpc` in validation, not at runtime.
- [ ] Re-run:

```bash
cargo test -p pi-headless --test args
cargo test -p pi-headless --test model_output
cargo test -p pi-cli --test smoke list_models
```

Expected: PASS.

### Task 5: Phase 4A Regression Gate

**Files:** Rust workspace touched by Phase 4A.

- [ ] Run:

```bash
cargo test -p pi-model-resolver --test resolver
cargo test -p pi-provider-registry --test registry
cargo test -p pi-headless --test args
cargo test -p pi-headless --test model_output
cargo test -p pi-cli --test smoke
```

Expected: PASS.

- [ ] Run:

```bash
cargo fmt --all -- --check
cargo clippy -p pi-headless --all-targets -- -D warnings
cargo clippy -p pi-model-resolver --all-targets -- -D warnings
cargo clippy -p pi-provider-registry --all-targets -- -D warnings
```

Expected: PASS.

- [ ] Run:

```bash
git status --short
```

- [ ] Confirm only intended 4A files are modified.
- [ ] Do not commit unless the user asks.

---

## Phase 4B File Structure

Create:

- `crates/pi-headless/src/config_check.rs`
- `crates/pi-headless/tests/config_check.rs`

Modify:

- `crates/pi-headless/src/args.rs`
- `crates/pi-headless/src/lib.rs`
- `crates/pi-app-config/src/paths.rs`
- `crates/pi-app-config/src/settings.rs`
- `crates/pi-app-config/src/auth_file.rs`
- `crates/pi-app-config/tests/settings.rs`
- `crates/pi-auth-config/src/env.rs`
- `crates/pi-auth-config/tests/env.rs`
- `crates/pi-cli/tests/smoke.rs`

### Task 6: Add Config Check Args

**Source TypeScript:**

- `packages/coding-agent/src/cli/args.ts`
- `packages/coding-agent/src/config.ts`

**Files:**

- Modify: `crates/pi-headless/src/args.rs`
- Modify: `crates/pi-headless/tests/args.rs`

- [ ] Add failing parse and validation tests for `--config-check`.
- [ ] Add control-operation conflict tests once more than one control operation exists:

```rust
#[test]
fn validation_rejects_two_control_operations() {
    let cli = Cli::parse_from(["pi", "--list-models", "--config-check"]);
    assert_eq!(cli.validate().unwrap_err(), ValidationError::ControlOperationConflict);
}
```

- [ ] Run `cargo test -p pi-headless --test args`.
- [ ] Implement `ControlOperation::ConfigCheck`.
- [ ] Re-run targeted test.

### Task 7: Implement Config Diagnostics

**Source TypeScript:**

- `packages/coding-agent/src/core/settings-manager.ts`
- `packages/coding-agent/src/core/auth-storage.ts`
- `packages/ai/src/env-api-keys.ts`

**Files:**

- Create: `crates/pi-headless/src/config_check.rs`
- Create: `crates/pi-headless/tests/config_check.rs`
- Modify: `crates/pi-headless/src/lib.rs`
- Modify: `crates/pi-cli/tests/smoke.rs`

- [ ] Add failing tests for:
  - missing auth reports `present: false`.
  - env auth reports `selectedSource: "environment"`.
  - auth-file auth reports `selectedSource: "auth_file"`.
  - env auth wins when both env and auth file are present.
  - invalid base URL reports status `invalid`.
  - secret values do not appear in text or JSON output.
- [ ] Run:

```bash
cargo test -p pi-headless --test config_check
```

Expected: FAIL.

- [ ] Implement `ConfigDiagnostics`, `AuthDiagnostic`, and `BaseUrlDiagnostic`.
- [ ] Use `AgentPaths`, `SettingsFile`, `AuthFile`, and `ProcessEnv`.
- [ ] Do not construct an OpenAI provider client.
- [ ] Route `ControlOperation::ConfigCheck`.
- [ ] Re-run:

```bash
cargo test -p pi-headless --test config_check
cargo test -p pi-cli --test smoke config_check
```

Expected: PASS.

---

## Phase 4C File Structure

Create:

- `crates/pi-headless/src/session_control.rs`
- `crates/pi-headless/tests/session_control.rs`

Modify:

- `crates/pi-headless/src/args.rs`
- `crates/pi-headless/src/lib.rs`
- `crates/pi-session/src/store.rs`
- `crates/pi-session/src/tree.rs`
- `crates/pi-session/src/lib.rs`
- `crates/pi-session/tests/jsonl_store.rs`
- `crates/pi-cli/tests/smoke.rs`

### Task 8: Add Session Control Args

**Source TypeScript:**

- `packages/coding-agent/src/cli/args.ts`

**Files:**

- Modify: `crates/pi-headless/src/args.rs`
- Modify: `crates/pi-headless/tests/args.rs`

- [ ] Add failing parse and validation tests for:
  - `--list-sessions`
  - `--show-session <path-or-id>`
  - `--export-session <path-or-id>`
  - `--export-format text|json`
- [ ] Validate `--export-format` is only meaningful with `--export-session`.
- [ ] Validate session controls conflict with other control operations.
- [ ] Run `cargo test -p pi-headless --test args`.
- [ ] Implement `ControlOperation::{ListSessions, ShowSession, ExportSession}` and `ExportFormat`.
- [ ] Re-run targeted tests.

### Task 9: Add Session Listing And Lookup APIs

**Source TypeScript:**

- `packages/coding-agent/src/core/session-manager.ts`
- `packages/coding-agent/src/core/session-cwd.ts`

**Files:**

- Modify: `crates/pi-session/src/store.rs`
- Modify: `crates/pi-session/src/lib.rs`
- Modify: `crates/pi-session/tests/jsonl_store.rs`

- [ ] Add failing tests for:
  - list sessions from directory.
  - sort by modified time descending.
  - resolve by path.
  - resolve by exact id.
  - resolve by unambiguous partial id.
  - reject ambiguous partial id.
- [ ] Run:

```bash
cargo test -p pi-session --test jsonl_store session
```

Expected: FAIL.

- [ ] Add `SessionSummary`.
- [ ] Add `list_sessions(dir) -> Result<Vec<SessionSummary>, SessionError>`.
- [ ] Add `resolve_session(dir, selector) -> Result<PathBuf, SessionError>`.
- [ ] Re-run targeted tests.

### Task 10: Add Session Show And Export

**Source TypeScript:**

- `packages/coding-agent/src/core/session-manager.ts`
- `packages/coding-agent/src/core/export-html/index.ts`

**Files:**

- Modify: `crates/pi-session/src/tree.rs`
- Create: `crates/pi-headless/src/session_control.rs`
- Create: `crates/pi-headless/tests/session_control.rs`
- Modify: `crates/pi-headless/src/lib.rs`
- Modify: `crates/pi-cli/tests/smoke.rs`

- [ ] Add failing tests for:
  - show session metadata.
  - text export uses active branch from last entry.
  - JSON export preserves complete supported entries.
  - JSON mode with `--export-format text` wraps the text payload under `content`.
  - empty session export returns a clear error.
- [ ] Run:

```bash
cargo test -p pi-headless --test session_control
```

Expected: FAIL.

- [ ] Add `active_branch_entries()` as a public or crate-level API if needed.
- [ ] Implement session text writer.
- [ ] Implement JSON wrapper for text exports with `format: "text"` and `content`.
- [ ] Implement session JSON writer.
- [ ] Route session control operations in `pi_headless::run`.
- [ ] Re-run targeted tests and smoke tests.

---

## Phase 4D File Structure

Modify:

- `crates/pi-rpc/src/types.rs`
- `crates/pi-rpc/src/handler.rs`
- `crates/pi-rpc/tests/protocol.rs`
- `crates/pi-headless/src/rpc_loop.rs`
- `crates/pi-headless/src/lib.rs`
- `crates/pi-headless/tests/rpc_loop.rs`
- `crates/pi-cli/tests/smoke.rs`

### Task 11: Enrich RPC State Types

**Source TypeScript:**

- `packages/coding-agent/src/modes/rpc/rpc-types.ts`

**Files:**

- Modify: `crates/pi-rpc/src/types.rs`
- Modify: `crates/pi-rpc/tests/protocol.rs`

- [ ] Add failing serialization test:

```rust
#[test]
fn state_serializes_tui_fields() {
    let state = fixture_state_with_tui_fields();
    let value = serde_json::to_value(state).unwrap();
    assert_eq!(value["protocolVersion"], "pi-rpc-v0");
    assert_eq!(value["providerId"], "openai");
    assert_eq!(value["activePrompt"], false);
}
```

- [ ] Run:

```bash
cargo test -p pi-rpc --test protocol state_serializes_tui_fields
```

Expected: FAIL.

- [ ] Add optional fields to `RpcSessionState`:
  - `protocolVersion`
  - `sessionPath`
  - `cwd`
  - `providerId`
  - `modelId`
  - `toolNames`
  - `activePrompt`
- [ ] If clippy reports `large_enum_variant` for `RpcResponseResult::State`, box the `RpcSessionState` field without changing the serde JSON shape.
- [ ] Re-run targeted test.

### Task 12: Populate Enriched RPC State

**Source TypeScript:**

- `packages/coding-agent/src/modes/rpc/rpc-mode.ts`
- `packages/coding-agent/src/modes/rpc/jsonl.ts`
- `packages/coding-agent/src/modes/rpc/rpc-client.ts`

**Files:**

- Modify: `crates/pi-headless/src/rpc_loop.rs`
- Modify: `crates/pi-headless/src/lib.rs`
- Modify: `crates/pi-headless/tests/rpc_loop.rs`
- Modify: `crates/pi-cli/tests/smoke.rs`

- [ ] Add failing RPC loop test for `get_state` fields.
- [ ] Run:

```bash
cargo test -p pi-headless --test rpc_loop get_state
```

Expected: FAIL.

- [ ] Carry session path, cwd, provider id, model id, selected tool names, and active prompt flag into `AgentRpcRuntime`.
- [ ] Set `activePrompt` true only while a prompt command is running.
- [ ] Keep existing prompt, abort, and shutdown wire behavior.
- [ ] Re-run:

```bash
cargo test -p pi-rpc --test protocol
cargo test -p pi-headless --test rpc_loop
cargo test -p pi-cli --test smoke mock_openai_text_rpc_mode_handles_prompt_get_state_and_shutdown
```

Expected: PASS.

---

## Final Workspace Verification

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

- [ ] Confirm only intended Phase 4 files are modified.
- [ ] Do not run `npm run check`.
- [ ] Do not commit unless the user asks.

## Functional Review Checklist

- [ ] Run CLI smoke coverage for every control operation in text and JSON mode where applicable.
- [ ] Confirm `--list-models` works without `OPENAI_API_KEY`.
- [ ] Confirm `--config-check` reports missing auth as diagnostics, not failure.
- [ ] Confirm no secret literal appears in config-check text, JSON, debug, or error output.
- [ ] Confirm `--list-sessions` ignores invalid JSONL files instead of failing the whole directory.
- [ ] Confirm `--show-session` and `--export-session` resolve absolute paths, exact ids, and unambiguous partial ids.
- [ ] Confirm ambiguous partial ids return a typed error.
- [ ] Confirm text export follows the active branch from the last non-header entry.
- [ ] Confirm JSON text export uses `format: "text"` and `content`.
- [ ] Confirm JSON entry export uses `format: "json"` and `entries`.
- [ ] Confirm RPC `get_state` includes the Phase 5 handoff fields.
- [ ] Confirm prompt text, prompt JSON, and prompt RPC paths still pass existing smoke tests.

## Performance Review Checklist

- [ ] Confirm `--list-models` does not load settings, sessions, auth, or provider clients.
- [ ] Confirm `--config-check` performs no network calls.
- [ ] Inspect session listing complexity and document it as `O(files + entries read)`.
- [ ] Inspect session export complexity and document it as one selected JSONL read plus one active-branch walk.
- [ ] Inspect RPC `get_state` message-count calculation and document potential Phase 5 caching if TUI polling makes it hot.
- [ ] Confirm no new dependency is introduced only for formatting filesystem timestamps.

## Review Checklist

- [ ] No TypeScript runtime call path was added.
- [ ] Control operations route before prompt loading.
- [ ] `--mode json` is the only JSON output switch.
- [ ] `--mode rpc`, `--stdin`, and `--print` are rejected with controls.
- [ ] Model listing requires no auth.
- [ ] Config diagnostics never print secrets.
- [ ] Config diagnostics report selected and detected auth sources.
- [ ] Session partial id lookup rejects ambiguity.
- [ ] Session export follows the last-entry active branch rule.
- [ ] RPC state includes fields needed by Phase 5 TUI.
- [ ] Rust fmt, test, and clippy gates pass.
