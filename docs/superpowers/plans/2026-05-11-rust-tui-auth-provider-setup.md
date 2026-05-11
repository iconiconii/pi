# Rust TUI Auth Provider Setup Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add Rust-native OpenAI API-key login/logout, auth/settings persistence, provider readiness, and auth-aware model setup in the Rust TUI without TypeScript fallback.

**Architecture:** Keep filesystem auth/settings writes in `pi-app-config`, provider setup orchestration in `pi-app-core`, and UI state/rendering in `pi-tui`. The TUI should only call core setup APIs while idle, mask secret input, and rebuild the runtime after safe auth/model changes.

**Tech Stack:** Rust 2024, `serde_json`, `url`, `ratatui`, `crossterm`, `tokio`, `pi-app-config`, `pi-app-core`, `pi-tui`, existing OpenAI provider/model crates.

---

## Source Mapping Rule

Read these files before implementation:

- `docs/superpowers/specs/2026-05-11-rust-tui-auth-provider-setup-design.md`
- `crates/pi-app-config/src/auth_file.rs`
- `crates/pi-app-config/src/settings.rs`
- `crates/pi-app-config/src/error.rs`
- `crates/pi-app-config/src/paths.rs`
- `crates/pi-app-config/tests/auth_file.rs`
- `crates/pi-app-config/tests/settings.rs`
- `crates/pi-app-core/src/config.rs`
- `crates/pi-app-core/src/runtime_factory.rs`
- `crates/pi-app-core/src/prompt_run.rs`
- `crates/pi-app-core/src/lib.rs`
- `crates/pi-tui/src/app.rs`
- `crates/pi-tui/src/event_loop.rs`
- `crates/pi-tui/src/keymap.rs`
- `crates/pi-tui/src/view.rs`
- `crates/pi-tui/src/error.rs`
- `crates/pi-tui/tests/app.rs`
- `crates/pi-tui/tests/event_loop.rs`
- `crates/pi-tui/tests/keymap.rs`
- `crates/pi-tui/tests/view.rs`
- `packages/coding-agent/src/core/auth-storage.ts`
- `packages/coding-agent/src/core/auth-guidance.ts`
- `packages/coding-agent/src/modes/interactive/components/oauth-selector.ts`
- `packages/coding-agent/src/modes/interactive/components/login-dialog.ts`
- `packages/coding-agent/src/modes/interactive/interactive-mode.ts`

Reference only, do not port in this phase:

- OAuth/subscription auth flows.
- Dynamic provider/model registration.
- Full TypeScript model registry availability logic.
- Full settings/keybinding editor.
- TypeScript `Editor` behavior.

## Scope Decisions

- Implement Phase 5D only.
- Support only Rust live OpenAI API-key setup.
- Preserve the current Rust auth precedence: environment auth wins over auth-file auth.
- Use Rust catalog/setup default `gpt-5` after login when no valid configured default exists.
- Do not use TypeScript `defaultModelPerProvider`.
- Do not add a TypeScript fallback, bridge, shell-out, or Node path.
- Do not modify `packages/*`.
- Do not run `npm run dev`, `npm run build`, or `npm test`.
- Run `npm run check` after code changes as required by AGENTS.md.
- Do not commit unless the coordinator or user explicitly asks. Subagents must report changed files instead of committing.

## File Structure

Create:

- `crates/pi-app-config/src/safe_write.rs`: shared same-directory temp-write and rename helper with best-effort Unix permissions.
- `crates/pi-app-core/src/provider_setup.rs`: provider readiness, auth save/logout, default model persistence, runtime rebuild helpers.
- `crates/pi-app-core/tests/provider_setup.rs`: core provider setup tests.
- `crates/pi-tui/src/auth_setup.rs`: TUI auth setup state and secret-input model.
- `crates/pi-tui/tests/auth_setup.rs`: TUI auth setup state/render/security tests.

Modify:

- `crates/pi-app-config/src/auth_file.rs`: add raw-preserving update/remove APIs for OpenAI API-key auth.
- `crates/pi-app-config/src/settings.rs`: add raw-preserving default provider/model updates.
- `crates/pi-app-config/src/error.rs`: add typed write/serialize errors without secret leakage.
- `crates/pi-app-config/src/lib.rs`: export safe write/update APIs as needed.
- `crates/pi-app-config/tests/auth_file.rs`: auth write/remove/redaction tests.
- `crates/pi-app-config/tests/settings.rs`: settings write/preserve tests.
- `crates/pi-app-core/src/lib.rs`: export provider setup API.
- `crates/pi-app-core/src/runtime_factory.rs`: expose Rust OpenAI setup default model constant/helper.
- `crates/pi-tui/src/app.rs`: add auth setup overlay state and commands.
- `crates/pi-tui/src/event_loop.rs`: wire login/logout/model auth readiness and idle-only persistence.
- `crates/pi-tui/src/keymap.rs`: add configurable login/logout/auth-entry actions.
- `crates/pi-tui/src/view.rs`: render auth provider selector and masked secret-entry modal.
- `crates/pi-tui/src/error.rs`: add auth setup error variants.
- `crates/pi-tui/src/lib.rs`: export `auth_setup`.
- `crates/pi-tui/tests/app.rs`: app command/state tests.
- `crates/pi-tui/tests/event_loop.rs`: integration tests for persistence, busy handling, env-over-file.
- `crates/pi-tui/tests/keymap.rs`: default binding and mode tests.
- `crates/pi-tui/tests/view.rs`: masked render and guidance tests.
- `Cargo.lock`: only if dependency graph changes; avoid new dependencies unless required.

Do not modify:

- `packages/*`
- `crates/pi-headless/*`, unless a narrow import update is required by moving existing shared logic into `pi-app-core`.
- `packages/ai/src/models.generated.ts`

## Reviewer Gates

Reject the implementation if:

- Raw API keys appear in rendered buffers, transcript entries, `Debug`, `Display`, errors, panic messages, or test snapshots.
- Auth/settings writes are implemented directly in `pi-tui`.
- Auth writes replace the full JSON with only OpenAI and discard unrelated providers.
- Runtime rebuild, auth save/logout, or model persistence can happen while a prompt is running.
- Model selection uses TypeScript defaults or TypeScript provider metadata.
- Key handling bypasses `TuiAction`/`Keymap`.
- Tests require a real provider, real API key, or paid tokens.
- `npm run check` is omitted from final verification after code changes.

After each task, implementer must report:

- exact files changed,
- test commands and output,
- whether any secret-leak assertions were added or updated,
- any deviation from this plan.

---

## Task 1: Safe Auth File Updates In `pi-app-config`

**Files:**

- Create: `crates/pi-app-config/src/safe_write.rs`
- Modify: `crates/pi-app-config/src/auth_file.rs`
- Modify: `crates/pi-app-config/src/error.rs`
- Modify: `crates/pi-app-config/src/lib.rs`
- Modify: `crates/pi-app-config/tests/auth_file.rs`

- [ ] **Step 1: Write failing auth update tests**

Add tests in `crates/pi-app-config/tests/auth_file.rs`:

```rust
#[test]
fn save_openai_api_key_creates_auth_file_and_reloads() {
    let temp = tempfile::tempdir().unwrap();
    let auth_path = temp.path().join("nested").join("auth.json");

    AuthFile::save_openai_api_key(&auth_path, "sk-phase5d-secret", None).unwrap();
    let loaded = AuthFile::load(&auth_path).unwrap();

    let Some(AuthFileCredential::ApiKey(openai)) = loaded.openai() else {
        panic!("expected saved OpenAI credential");
    };
    assert_eq!(openai.api_key.as_str(), "sk-phase5d-secret");
    assert_eq!(openai.base_url, None);
}

#[test]
fn save_openai_api_key_preserves_unrelated_provider_entries() {
    let temp = tempfile::tempdir().unwrap();
    let auth_path = temp.path().join("auth.json");
    std::fs::write(
        &auth_path,
        r#"{"anthropic":{"type":"api_key","key":"sk-ant-secret"},"custom":{"x":1}}"#,
    )
    .unwrap();

    AuthFile::save_openai_api_key(&auth_path, "sk-openai-secret", None).unwrap();
    let raw: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&auth_path).unwrap()).unwrap();

    assert_eq!(raw["anthropic"]["key"], "sk-ant-secret");
    assert_eq!(raw["custom"]["x"], 1);
    assert_eq!(raw["openai"]["type"], "api_key");
    assert_eq!(raw["openai"]["key"], "sk-openai-secret");
}

#[test]
fn remove_openai_credential_preserves_other_entries() {
    let temp = tempfile::tempdir().unwrap();
    let auth_path = temp.path().join("auth.json");
    std::fs::write(
        &auth_path,
        r#"{"openai":{"type":"api_key","key":"sk-openai-secret"},"other":{"type":"api_key","key":"keep"}}"#,
    )
    .unwrap();

    AuthFile::remove_openai(&auth_path).unwrap();
    let raw: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&auth_path).unwrap()).unwrap();

    assert!(raw.get("openai").is_none());
    assert_eq!(raw["other"]["key"], "keep");
}

#[test]
fn auth_write_errors_do_not_leak_secret() {
    let temp = tempfile::tempdir().unwrap();
    let auth_path = temp.path().join("auth.json");
    std::fs::write(&auth_path, "{ not json").unwrap();

    let err = AuthFile::save_openai_api_key(&auth_path, "sk-phase5d-secret", None).unwrap_err();

    assert!(!err.to_string().contains("sk-phase5d-secret"));
    assert!(!format!("{err:?}").contains("sk-phase5d-secret"));
}
```

On Unix, add a permissions test behind `#[cfg(unix)]` that asserts the written auth file mode is `0o600`.

- [ ] **Step 2: Run failing tests**

Run:

```bash
cargo test -p pi-app-config --test auth_file
```

Expected before implementation: FAIL because save/remove APIs do not exist.

- [ ] **Step 3: Implement safe write helper**

Create `crates/pi-app-config/src/safe_write.rs` with:

- `pub(crate) fn write_json_file(path: &Path, value: &serde_json::Value) -> Result<(), AppConfigError>`
- create parent directory if needed,
- serialize with `serde_json::to_vec_pretty`,
- write to a temp path in the same directory,
- best-effort Unix permissions: parent `0o700`, temp/auth file `0o600`,
- rename temp file into place,
- remove temp file on error best-effort.

Do not include payload contents in errors.

- [ ] **Step 4: Implement auth update APIs**

In `AuthFile`, add:

```rust
pub fn save_openai_api_key(
    path: impl AsRef<Path>,
    key: impl Into<String>,
    base_url: Option<Url>,
) -> Result<(), AppConfigError>

pub fn remove_openai(path: impl AsRef<Path>) -> Result<(), AppConfigError>
```

Implementation notes:

- Use raw `serde_json::Map<String, Value>` so unknown providers survive.
- Missing file starts from an empty object.
- Malformed JSON returns a typed parse error and must not leak the key.
- The saved `baseUrl` field is included only when `base_url` is `Some`.

- [ ] **Step 5: Run tests**

Run:

```bash
cargo test -p pi-app-config --test auth_file
```

Expected: PASS.

Reviewer check:

- Auth writes are not in TUI.
- Secret value is not embedded in error variants.
- Unknown provider JSON survives update/remove.

---

## Task 2: Settings Default Provider/Model Updates

**Files:**

- Modify: `crates/pi-app-config/src/settings.rs`
- Modify: `crates/pi-app-config/src/error.rs`
- Modify: `crates/pi-app-config/tests/settings.rs`
- Read: `crates/pi-app-config/src/safe_write.rs`

- [ ] **Step 1: Write failing settings update tests**

Add tests in `crates/pi-app-config/tests/settings.rs`:

```rust
#[test]
fn update_default_model_creates_settings_file() {
    let temp = tempfile::tempdir().unwrap();
    let settings_path = temp.path().join("settings.json");

    SettingsFile::update_defaults(&settings_path, Some("openai"), Some("gpt-5")).unwrap();
    let settings = SettingsFile::load(&settings_path).unwrap();

    assert_eq!(settings.headless.default_provider.as_deref(), Some("openai"));
    assert_eq!(settings.headless.default_model.as_deref(), Some("gpt-5"));
}

#[test]
fn update_default_model_preserves_unrelated_settings() {
    let temp = tempfile::tempdir().unwrap();
    let settings_path = temp.path().join("settings.json");
    std::fs::write(
        &settings_path,
        r#"{"theme":"dark","sessionDir":"/tmp/sessions","defaultProvider":"openai","defaultModel":"gpt-5-mini"}"#,
    )
    .unwrap();

    SettingsFile::update_defaults(&settings_path, Some("openai"), Some("gpt-5")).unwrap();
    let raw: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&settings_path).unwrap()).unwrap();

    assert_eq!(raw["theme"], "dark");
    assert_eq!(raw["sessionDir"], "/tmp/sessions");
    assert_eq!(raw["defaultProvider"], "openai");
    assert_eq!(raw["defaultModel"], "gpt-5");
}

#[test]
fn clear_default_model_removes_default_keys_only() {
    let temp = tempfile::tempdir().unwrap();
    let settings_path = temp.path().join("settings.json");
    std::fs::write(
        &settings_path,
        r#"{"theme":"dark","defaultProvider":"openai","defaultModel":"gpt-5"}"#,
    )
    .unwrap();

    SettingsFile::update_defaults(&settings_path, None, None).unwrap();
    let raw: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&settings_path).unwrap()).unwrap();

    assert_eq!(raw["theme"], "dark");
    assert!(raw.get("defaultProvider").is_none());
    assert!(raw.get("defaultModel").is_none());
}
```

- [ ] **Step 2: Run failing tests**

Run:

```bash
cargo test -p pi-app-config --test settings
```

Expected before implementation: FAIL because `update_defaults` does not exist.

- [ ] **Step 3: Implement settings update API**

Add:

```rust
pub fn update_defaults(
    path: impl AsRef<Path>,
    provider: Option<&str>,
    model: Option<&str>,
) -> Result<(), AppConfigError>
```

Implementation notes:

- Missing file starts from `{}`.
- Preserve unrelated keys and unknown settings.
- `Some("")` should be treated like `None` or rejected consistently; prefer trimming and removing empty values.
- Reuse `safe_write::write_json_file`.

- [ ] **Step 4: Run tests**

Run:

```bash
cargo test -p pi-app-config
```

Expected: PASS.

Reviewer check:

- Settings updates are narrow.
- No full settings editor is introduced.

---

## Task 3: Core Provider Setup API

**Files:**

- Create: `crates/pi-app-core/src/provider_setup.rs`
- Create: `crates/pi-app-core/tests/provider_setup.rs`
- Modify: `crates/pi-app-core/src/lib.rs`
- Modify: `crates/pi-app-core/src/runtime_factory.rs`
- Read: `crates/pi-app-core/src/config.rs`
- Read: `crates/pi-model-resolver/src/resolver.rs`
- Read: `crates/pi-provider-registry/src/registry.rs`

- [ ] **Step 1: Write failing core setup tests**

Create `crates/pi-app-core/tests/provider_setup.rs` with tests for:

```rust
#[test]
fn provider_setup_reports_env_auth_before_stored_auth() {
    // Create temp PI_CODING_AGENT_DIR with auth.json containing OpenAI.
    // Pass env containing OPENAI_API_KEY.
    // Assert OpenAI row selected_auth_source == Environment and stored_auth_present == true.
}

#[test]
fn provider_setup_reports_stored_auth_when_env_absent() {
    // Save auth.json OpenAI key.
    // Assert selected_auth_source == AuthFile.
}

#[test]
fn save_openai_api_key_persists_auth_and_default_model() {
    // Call core save API.
    // Reload CoreConfig and assert auth file is present.
    // Load settings and assert defaultProvider=openai, defaultModel=gpt-5.
}

#[test]
fn save_openai_api_key_preserves_existing_valid_openai_default_model() {
    // Seed settings defaultProvider=openai/defaultModel=gpt-5-mini.
    // Call core save API.
    // Assert defaultModel remains gpt-5-mini instead of being overwritten with gpt-5.
}

#[test]
fn logout_openai_removes_stored_auth_but_keeps_settings() {
    // Save auth and settings, logout.
    // Assert auth file has no openai credential.
    // Assert settings defaultProvider/defaultModel remain unchanged.
}

#[test]
fn unsupported_provider_returns_typed_error() {
    // Attempt save/logout for "anthropic".
    // Assert AppCoreError/provider setup error names provider without secret.
}
```

- [ ] **Step 2: Run failing tests**

Run:

```bash
cargo test -p pi-app-core --test provider_setup
```

Expected before implementation: FAIL because provider setup module does not exist.

- [ ] **Step 3: Add model default helper**

In `runtime_factory.rs`, expose:

```rust
pub const OPENAI_SETUP_DEFAULT_MODEL: &str = "gpt-5";
```

Add or use a helper that verifies this model is prompt-capable through the Rust resolver/catalog.

- [ ] **Step 4: Implement provider setup types**

In `provider_setup.rs`, add focused public types:

```rust
pub enum CoreAuthSource {
    Environment,
    AuthFile,
}

pub struct CoreProviderSetupRow {
    pub provider_id: String,
    pub provider_display_name: String,
    pub auth_kind: CoreAuthKind,
    pub selected_auth_source: Option<CoreAuthSource>,
    pub stored_auth_present: bool,
    pub env_auth_present: bool,
    pub default_model_id: Option<String>,
    pub prompt_model_count: usize,
}

pub enum CoreAuthKind {
    ApiKey,
}
```

Add APIs:

```rust
pub fn list_provider_setup_rows(config: &CoreConfig, env: &impl EnvProvider)
    -> Result<Vec<CoreProviderSetupRow>, AppCoreError>;

pub fn save_provider_api_key(
    config: &CoreConfig,
    provider_id: &str,
    api_key: &str,
) -> Result<(), AppCoreError>;

pub fn logout_provider(
    config: &CoreConfig,
    provider_id: &str,
) -> Result<(), AppCoreError>;

pub fn persist_default_model_for_provider(
    config: &CoreConfig,
    provider_id: &str,
    model_id: &str,
) -> Result<(), AppCoreError>;
```

Implementation notes:

- Support only `openai`.
- Empty API keys return typed validation errors.
- Environment auth source wins over auth file in readiness rows.
- Saving auth persists default `openai/gpt-5` when settings do not already contain a prompt-capable OpenAI default.
- Use `SettingsFile::update_defaults` and `AuthFile::save_openai_api_key`.

- [ ] **Step 5: Export errors**

Add typed `AppCoreError` variants as needed:

- `UnsupportedProviderSetup { provider: String }`
- `EmptyApiKey`
- `DefaultModelUnavailable { provider: String, model: String }`

Error displays must not include the API key.

- [ ] **Step 6: Run tests**

Run:

```bash
cargo test -p pi-app-core --test provider_setup
cargo test -p pi-app-core
```

Expected: PASS.

Reviewer check:

- `pi-app-core` owns provider setup orchestration.
- No TUI-specific types leak into core.
- Default model source is `gpt-5` from Rust code.

---

## Task 4: TUI Auth Setup State, Keymap, And Rendering

**Files:**

- Create: `crates/pi-tui/src/auth_setup.rs`
- Create: `crates/pi-tui/tests/auth_setup.rs`
- Modify: `crates/pi-tui/src/lib.rs`
- Modify: `crates/pi-tui/src/app.rs`
- Modify: `crates/pi-tui/src/keymap.rs`
- Modify: `crates/pi-tui/src/view.rs`
- Modify: `crates/pi-tui/tests/app.rs`
- Modify: `crates/pi-tui/tests/keymap.rs`
- Modify: `crates/pi-tui/tests/view.rs`

- [ ] **Step 1: Write failing auth setup state tests**

In `crates/pi-tui/tests/auth_setup.rs`, cover:

```rust
#[test]
fn secret_input_masks_value() {
    let mut entry = SecretInput::default();
    entry.push('s');
    entry.push('k');
    entry.push('-');
    entry.push('x');

    assert_eq!(entry.value(), "sk-x");
    assert_eq!(entry.masked(), "****");
}

#[test]
fn empty_secret_is_invalid() {
    let entry = SecretInput::default();
    assert!(entry.validated_value().is_err());
}
```

In `app.rs` tests, cover:

- `OpenLogin` produces an `AppCommand::OpenLogin`.
- Opening API-key entry uses auth setup overlay, not prompt input.
- Auth cancel restores no overlay and leaves prompt input unchanged.

In `keymap.rs` tests, cover default bindings:

- login action resolves in normal mode.
- logout action resolves in normal mode.
- auth entry confirm/cancel/delete resolve only in auth-entry mode or a mode that cannot conflict with normal prompt input.

In `view.rs` tests, render a sentinel secret and assert it is absent from the frame buffer.

- [ ] **Step 2: Run failing tests**

Run:

```bash
cargo test -p pi-tui --test auth_setup
cargo test -p pi-tui --test keymap
cargo test -p pi-tui --test view
cargo test -p pi-tui --test app
```

Expected before implementation: FAIL because auth setup types/actions do not exist.

- [ ] **Step 3: Implement auth setup state**

Create `auth_setup.rs` with:

- `SecretInput` storing the raw value privately.
- `masked()` returning an ASCII mask of equal character count, e.g. `"*".repeat(...)`.
- `validated_value()` returning a typed error for empty or whitespace-only input.
- `AuthSetupOverlay` or equivalent state for provider selection and API-key entry.

Do not derive `Debug` for a type containing the raw secret unless the implementation redacts the value manually.

- [ ] **Step 4: Extend app commands and selector kinds**

Add:

- `TuiAction::OpenLogin`
- `TuiAction::OpenLogout`
- auth entry actions if the design uses a dedicated mode,
- `AppCommand::OpenLogin`
- `AppCommand::OpenLogout`
- `AppCommand::ConfirmLoginProvider { provider_id: String }`
- `AppCommand::SubmitApiKey { provider_id: String, api_key: String }`
- `AppCommand::ConfirmLogoutProvider { provider_id: String }`
- cancel command/state as needed.

Add a new app-level overlay distinct from `selector_overlay` if that keeps auth entry clearer.

- [ ] **Step 5: Extend keymap modes**

Add a mode such as `KeymapMode::AuthEntry` if needed. Default logout binding must be representable by current `key_id` support. Prefer `ctrl+o` if `ctrl+shift+l` cannot be distinguished reliably.

All defaults must go through `default_keys_by_mode`.

- [ ] **Step 6: Render auth overlays**

In `view.rs`, render:

- provider setup selector rows,
- logout selector rows,
- API-key entry modal with masked input only,
- empty/guidance states.

The frame buffer must not contain the raw sentinel key.

- [ ] **Step 7: Run tests**

Run:

```bash
cargo test -p pi-tui --test auth_setup
cargo test -p pi-tui --test keymap
cargo test -p pi-tui --test view
cargo test -p pi-tui --test app
```

Expected: PASS.

Reviewer check:

- Raw secret value is private and redacted in debug/rendering.
- Normal prompt input is not used for API-key entry.
- No hardcoded key checks are introduced.

---

## Task 5: Wire TUI Provider Setup To Core Persistence

**Files:**

- Modify: `crates/pi-tui/src/event_loop.rs`
- Modify: `crates/pi-tui/src/error.rs`
- Modify: `crates/pi-tui/src/app.rs`
- Modify: `crates/pi-tui/tests/event_loop.rs`
- Modify: `crates/pi-tui/tests/view.rs`
- Read: `crates/pi-app-core/src/provider_setup.rs`
- Read: `crates/pi-app-core/src/prompt_run.rs`

- [ ] **Step 1: Write failing integration tests**

Extend `crates/pi-tui/tests/event_loop.rs` with tests:

```rust
#[test]
fn login_selector_lists_openai_auth_status() {
    // Temp config with no auth.
    // session.open_login_selector(&env)
    // Assert selector row contains OpenAI and unconfigured/login guidance.
}

#[tokio::test]
async fn opening_login_selector_while_running_is_busy_and_does_not_open_overlay() {
    // Running prompt in mock session.
    // Try session.open_login_selector(&env).
    // Assert BusyPrompt, no auth overlay opens, input/transcript/runtime state is unchanged.
}

#[tokio::test]
async fn opening_logout_selector_while_running_is_busy_and_does_not_open_overlay() {
    // Running prompt in mock session.
    // Try session.open_logout_selector(&env).
    // Assert BusyPrompt, no auth overlay opens, input/transcript/runtime state is unchanged.
}

#[test]
fn login_save_persists_auth_and_default_model() {
    // Temp config with no env auth.
    // Open login, enter sentinel key, submit.
    // Assert auth.json has openai api_key.
    // Assert settings.json has defaultProvider=openai/defaultModel=gpt-5.
    // Assert app provider/model is openai/gpt-5.
}

#[test]
fn login_cancel_does_not_mutate_auth_settings_or_prompt_input() {
    // Seed prompt input and no auth/settings files.
    // Start login, type sentinel key, cancel.
    // Assert files absent or unchanged and prompt input unchanged.
}

#[test]
fn logout_removes_stored_auth_but_reports_env_auth_still_active() {
    // Temp config with auth file and env OPENAI_API_KEY.
    // Logout openai.
    // Assert auth file openai removed.
    // Assert provider setup row selected source remains Environment.
    // Assert user-facing status/guidance says environment auth is still active.
}

#[tokio::test]
async fn login_while_running_is_busy_and_does_not_close_overlay_or_write_files() {
    // Running prompt in mock session.
    // Try to save auth.
    // Assert BusyPrompt, overlay remains, auth/settings unchanged, input unchanged.
}

#[tokio::test]
async fn confirm_logout_while_running_is_busy_and_does_not_write_files_or_close_overlay() {
    // Running prompt in mock session with logout overlay already open.
    // Try confirm_logout("openai", &env).
    // Assert BusyPrompt, overlay remains, auth/settings unchanged, input unchanged.
}
```

Add or update render tests to assert the sentinel secret is absent from transcript and frame output after a failed save.

- [ ] **Step 2: Run failing tests**

Run:

```bash
cargo test -p pi-tui --test event_loop
cargo test -p pi-tui --test view
```

Expected before implementation: FAIL because TUI is not wired to provider setup.

- [ ] **Step 3: Add `TuiSession` methods**

Add methods:

```rust
pub fn open_login_selector(&mut self, env: &impl EnvProvider) -> Result<(), TuiError>;
pub fn open_logout_selector(&mut self, env: &impl EnvProvider) -> Result<(), TuiError>;
pub fn begin_api_key_entry(&mut self, provider_id: impl Into<String>) -> Result<(), TuiError>;
pub fn submit_api_key(
    &mut self,
    provider_id: impl Into<String>,
    api_key: impl Into<String>,
    env: &impl EnvProvider,
) -> Result<(), TuiError>;
pub fn confirm_logout(
    &mut self,
    provider_id: impl Into<String>,
    env: &impl EnvProvider,
) -> Result<(), TuiError>;
```

Implementation notes:

- Call `self.runtime.ensure_idle()?` before any auth/settings/runtime mutation.
- Call `self.runtime.ensure_idle()?` before opening login/logout selectors; busy must not open or replace overlays.
- Save/logout through `pi-app-core::provider_setup`.
- Reload `CoreConfig` or update `self.config` after writing auth/settings.
- Rebuild idle runtime after successful login/default model selection.
- Keep overlay open on busy or validation errors.
- Close overlay only after successful save/logout or explicit cancel.

- [ ] **Step 4: Make model selector auth-aware**

Update `open_model_selector`:

- If no OpenAI auth source exists, either open an empty model selector with login guidance or return a typed guidance error that renders in the app.
- If auth exists, keep existing prompt-capable OpenAI rows.
- Confirming a model persists `defaultProvider=openai` and `defaultModel=<model>`.

- [ ] **Step 5: Update terminal event handling**

In `lib.rs`/`event_loop.rs`, route new actions:

- normal mode login/logout open,
- auth provider confirm,
- API-key entry char input/delete/submit/cancel,
- logout confirm/cancel.

Do not add direct key checks. Use `KeymapMode` from app overlay state.

- [ ] **Step 6: Run tests**

Run:

```bash
cargo test -p pi-tui --test event_loop
cargo test -p pi-tui --test view
cargo test -p pi-tui
```

Expected: PASS.

Reviewer check:

- Busy path does not mutate files or app state.
- Runtime rebuild uses Rust core path only.
- Missing auth guidance is user-facing and typed.

---

## Task 6: Final Integration, Regression, And Verification

**Files:**

- Modify only files needed to fix integration issues found by verification.
- Read: `docs/superpowers/specs/2026-05-11-rust-tui-auth-provider-setup-design.md`
- Read: this plan.

- [ ] **Step 1: Run targeted crate tests**

Run:

```bash
cargo fmt --all -- --check
cargo test -p pi-app-config
cargo test -p pi-app-core
cargo test -p pi-tui
cargo test -p pi-tui --test perf -- --ignored --nocapture
```

Expected: PASS. Record perf numbers.

- [ ] **Step 2: Run workspace and lints**

Run:

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
npm run check
git diff --check
```

Expected: PASS. `npm run check` must be run from the repo root.

- [ ] **Step 3: Secret leak audit**

Run:

```bash
rg -n "sk-phase5d-secret|sk-openai-secret|sk-tui-wiremock" crates docs
```

Expected: only test fixtures and assertions contain sentinel secrets; no source code, snapshots, rendered expected strings, or docs claim secrets are displayed. If implementation introduces a new sentinel, include it in this audit command.

- [ ] **Step 4: Completion audit**

Build a checklist from the spec acceptance criteria:

- Rust can save/remove OpenAI API-key auth.
- Rust persists default provider/model settings.
- TUI login/logout are action/keymap driven.
- API-key entry is masked.
- Model selector is auth-aware.
- Runtime replacement remains idle-only.
- Existing streaming/abort/session/model/scrollback behavior still passes.
- No TypeScript production path was added.
- Verification commands passed.

Expected: every item has file/test/command evidence.

Reviewer check:

- No unverified success claims.
- No hidden TS path or package change slipped in.
- No unrelated files are staged or committed.
