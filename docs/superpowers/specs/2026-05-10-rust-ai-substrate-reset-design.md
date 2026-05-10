# Rust AI Substrate Reset Design

Status: Draft for user review
Date: 2026-05-10

## Decision

Phase 2 establishes the Rust-first AI substrate that will eventually replace `packages/ai`, then support the full Rust rewrite of `packages/coding-agent` and `packages/tui`.

This phase is allowed to substantially reorganize the Rust workspace created in Phase 1. The goal is to stop treating the Phase 1 crates as fixed boundaries and instead shape the long-term Rust architecture around a provider-independent AI layer, real provider implementations, model resolution, auth/config, and a minimal CLI scaffold.

TypeScript production paths do not need to remain runnable in this branch. TypeScript source should remain in place as behavioral reference material, but this phase does not preserve TypeScript API compatibility, does not add Node wrappers, and does not add N-API bindings.

## Goals

- Create a Rust-first AI substrate that can replace `packages/ai` over later phases.
- Implement OpenAI Responses as the first real Rust-native provider.
- Introduce provider registry, model resolver, provider capability metadata, and auth/config primitives in Rust.
- Rework the Phase 1 runtime so it depends on the new Rust AI provider layer rather than the first-pass agent-local provider abstractions.
- Add mock HTTP/SSE tests for provider streaming without real API calls or paid tokens.
- Add ignored live smoke tests that can be run manually with `OPENAI_API_KEY` and
  `PI_OPENAI_SMOKE_MODEL`.
- Add a minimal Rust CLI scaffold for smoke flows and future production CLI replacement.
- Keep TypeScript source available as a reference while allowing TS production paths to be temporarily broken on this branch.

## Non-Goals

- No TypeScript API compatibility layer.
- No Node wrapper.
- No N-API binding.
- No requirement that existing TS production paths keep working during this phase.
- No deletion of TypeScript source in this phase.
- No full provider matrix migration.
- No Rust TUI rewrite.
- No complete production CLI replacement.
- No extension/plugin runtime replacement.
- No real provider calls in default tests.

## Workspace Direction

The Rust workspace should be reorganized around these long-term boundaries. Exact crate names can be refined in the implementation plan, but the intended structure is:

- `pi-ai-types`: provider-independent AI data model.
  - messages
  - content parts
  - tool definitions, tool calls, tool results
  - model identifiers and capabilities
  - usage and cost
  - stop reasons
  - provider diagnostics
  - stream events

- `pi-ai-provider`: provider abstraction and shared provider utilities.
  - `ProviderClient` trait
  - `ProviderRequest`
  - `ProviderEventStream`
  - provider error taxonomy
  - stream parsing helpers where provider-neutral
  - request/response redaction helpers

- `pi-provider-openai`: OpenAI Responses implementation.
  - request conversion
  - SSE parsing
  - text deltas
  - thinking/reasoning-compatible events where OpenAI exposes them
  - tool call assembly
  - stop reason conversion
  - usage conversion
  - OpenAI error conversion

- `pi-provider-registry`: provider registration and lookup.
  - built-in provider registry
  - provider capability metadata
  - model-to-provider selection
  - late binding of provider clients from config/auth

- `pi-model-resolver`: model resolution policy.
  - default provider/model
  - requested provider/model lookup
  - capability checks
  - fallback metadata for later production CLI use

- `pi-auth-config`: Rust config/auth/environment loading.
  - env var lookup such as `OPENAI_API_KEY`
  - auth file shape for future Rust replacement
  - provider-specific credential validation
  - redacted diagnostics

- `pi-ai-test-support`: test support for providers.
  - mock SSE server or in-process mock HTTP transport
  - canned OpenAI Responses streams
  - fixtures for text, tool calls, usage, stop, and error cases
  - live smoke helpers gated by `#[ignore]`

- `pi-agent-runtime`: agent prompt/tool loop.
  - depends on `pi-ai-types` and `pi-ai-provider`
  - keeps session/tool/runtime behavior from Phase 1
  - no longer owns generic AI provider types

- `pi-session`: session JSONL primitives.
  - should remain provider-independent
  - should use shared AI message types where possible

- `pi-tools`: built-in tools.
  - should remain agent/tool oriented
  - emits shared AI tool result shapes

- `pi-rpc`: typed in-memory protocol.
  - should remain Rust-native
  - may later become production JSONL protocol

- `pi-cli`: minimal Rust CLI scaffold.
  - smoke/example command only
  - enough to run the Rust runtime with OpenAI/mock configuration
  - not a production replacement yet

## Data Model Reset

Phase 1 placed several provider-facing types under `pi-agent-types`. Phase 2 should move AI-general types into `pi-ai-types`.

The target split is:

- AI-general:
  - provider request/response events
  - model IDs and capabilities
  - message/content/tool/usage shapes
  - provider errors and diagnostics

- Agent-specific:
  - session branch metadata
  - runtime events for UI/RPC
  - tool execution policy
  - prompt loop state

This split matters because `packages/ai` replacement should not depend on agent runtime concepts. The AI layer must be usable by future Rust CLI, Rust TUI, and any standalone Rust AI package.

## OpenAI Responses Provider

The OpenAI provider should implement the new `ProviderClient` trait and support the Responses API.

Required default test coverage:

- Text-only streaming response.
- Multiple text deltas merged into assistant content.
- Tool call streaming and argument assembly.
- Stop reason mapping.
- Usage parsing.
- Provider error response parsing.
- Network/transport error mapping.
- Request serialization for:
  - model
  - messages
  - tools
  - reasoning/thinking level where supported
  - provider-specific options where needed

The default test suite must use mock HTTP/SSE only. It must not require `OPENAI_API_KEY`, must not call real OpenAI endpoints, and must not spend tokens.

Optional live smoke:

- Add ignored tests, for example `#[ignore]`, that run only when explicitly requested.
- Require `OPENAI_API_KEY`.
- Require `PI_OPENAI_SMOKE_MODEL`; do not choose a default model that could spend tokens unexpectedly.
- Exercise one text response and one tool-call response if feasible.
- Print enough diagnostics to debug provider contract drift without exposing secrets.

## Provider Registry And Model Resolver

The provider registry should be small but real. It should support OpenAI first while leaving clear expansion points for later providers.

Registry responsibilities:

- Register built-in provider factories.
- Resolve provider IDs such as `openai`.
- Expose provider capability metadata.
- Construct provider clients from auth/config.

Model resolver responsibilities:

- Resolve a requested provider/model pair.
- Provide a default OpenAI model for smoke and CLI use.
- Validate that the model supports requested capabilities such as tools or reasoning.
- Return typed errors for unknown provider, unknown model, missing auth, and unsupported capability.

The resolver does not need full remote model listing in Phase 2. Static model metadata is acceptable, as long as the structure can later be replaced or supplemented by provider-native listing.

## Auth And Config

Phase 2 should introduce Rust auth/config primitives but keep them small.

Required:

- Read `OPENAI_API_KEY` from the environment.
- Read optional `OPENAI_BASE_URL` for OpenAI-compatible endpoints, local mock servers, and proxies.
- Return typed missing-auth errors.
- Redact secrets from diagnostics and errors.
- Provide enough configuration for tests and `pi-cli` smoke flows.

Optional if implementation remains small:

- Read an auth JSON file compatible with future Rust production use.
- Support timeout/retry options at the provider layer.

## Runtime Integration

`pi-agent-runtime` should be updated to use the new AI substrate.

Required:

- Replace Phase 1 provider-local types with `pi-ai-types` and `pi-ai-provider`.
- Keep fake/mock provider support for deterministic runtime tests.
- Add runtime tests proving OpenAI mock provider can drive:
  - text prompt flow
  - tool-call continuation flow
  - provider error flow
- Preserve typed runtime events and session persistence behavior.

The runtime should not know OpenAI-specific wire shapes. OpenAI conversion belongs in `pi-provider-openai`.

## Minimal CLI Scaffold

Add a Rust CLI crate, tentatively `pi-cli`, with one narrow purpose: exercise the Rust architecture from a binary.

Suggested commands:

- `pi-cli smoke --provider openai --model <model> --prompt <text>`
- `pi-cli smoke --mock openai-text`

The CLI can be minimal and developer-facing. It does not need to match existing TypeScript CLI flags. It does not replace `packages/coding-agent` production execution in this phase.

The CLI should:

- initialize auth/config
- resolve provider/model
- construct runtime
- run one prompt
- print runtime events as JSONL, one event per line

## TypeScript Boundary

The branch may leave TypeScript production paths broken. This is acceptable for Phase 2 because the user explicitly chose a Rust-first rewrite path.

Rules:

- Do not delete TypeScript source in Phase 2.
- Do not add compatibility wrappers.
- Do not spend effort preserving external TS package APIs.
- Use TypeScript only as behavioral reference when designing Rust equivalents.

This boundary should be revisited in a later deletion/archive phase once Rust replacements are complete.

## Error Handling

Rust errors should be typed and layered:

- AI/provider layer errors:
  - missing auth
  - invalid request
  - transport failure
  - provider HTTP error
  - malformed stream event
  - unsupported capability
  - rate limit/transient provider error

- Runtime errors:
  - session persistence failure
  - provider failure
  - abort
  - max tool iterations

- CLI errors:
  - config/auth setup failure
  - model resolution failure
  - runtime failure

Errors should include enough context for debugging while redacting secrets.

## Testing Strategy

Required verification groups:

- Serialization contract tests for `pi-ai-types`.
- Provider abstraction tests with fake/mock provider.
- OpenAI request JSON tests.
- OpenAI SSE parser tests.
- OpenAI mock HTTP/SSE integration tests.
- OpenAI error response tests.
- Auth/config tests for env var presence, absence, and redaction.
- Registry/model resolver tests.
- Runtime integration tests against mock OpenAI.
- CLI smoke tests that do not call real APIs.
- Ignored live smoke tests gated on `OPENAI_API_KEY` and `PI_OPENAI_SMOKE_MODEL`.

Phase 2 uses a Rust-only verification gate. The branch is allowed to temporarily break TypeScript production paths, so `npm run check` is not a required gate for this phase.

Commands must include:

- `cargo fmt --all -- --check`
- `cargo test --workspace`
- `cargo clippy --workspace --all-targets -- -D warnings`
- provider mock/smoke tests
- `pi-cli` mock smoke

Ignored live smoke tests are manual and not part of the default gate. They must require both `OPENAI_API_KEY` and `PI_OPENAI_SMOKE_MODEL`.

## Performance Expectations

Phase 2 should keep Rust runtime overhead small relative to provider network latency.

Minimum checks:

- Release-mode runtime/provider mock test.
- SSE parser micro-benchmark or repeated smoke timing.
- No obviously unbounded buffering for streaming text/tool deltas.
- No unnecessary process boundary in the Rust provider path.

This phase cannot prove end-to-end parity with Claude Code or the full TS production CLI because it still does not replace the production entry points. It can prove that the Rust provider/runtime path has low local overhead and correct streaming behavior under mock and optional live conditions.

## Migration Plan

Recommended implementation order:

1. Create `rust-ai-substrate-reset` branch/worktree from Phase 1.
2. Reorganize workspace crate boundaries.
3. Move AI-general types into `pi-ai-types`.
4. Define `pi-ai-provider` provider trait and errors.
5. Reconnect fake/mock provider to the new trait.
6. Add OpenAI request/response fixtures.
7. Implement OpenAI Responses request conversion.
8. Implement OpenAI SSE parser.
9. Implement mock HTTP/SSE OpenAI provider tests.
10. Add auth/config env loading.
11. Add provider registry and model resolver.
12. Update agent runtime to use the new provider layer.
13. Add `pi-cli` smoke scaffold.
14. Add ignored live smoke tests.
15. Run Rust verification and document TS gate status.

## Later Phases

After Phase 2:

- Phase 3: Rust headless CLI replacement.
- Phase 4: Rust session/config/export/list-models production parity.
- Phase 5: Rust TUI using a terminal UI stack such as `ratatui`/`crossterm`.
- Phase 6: migrate remaining providers.
- Phase 7: Rust plugin/extension model.
- Phase 8: delete or archive superseded TypeScript runtime packages.

## Open Questions

- None.
