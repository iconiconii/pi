# Rust Headless CLI/RPC Production Path Design

Status: Draft for user review
Date: 2026-05-10

## Decision

Phase 3 turns the Rust `pi-cli` crate from a smoke-test scaffold into the first real Rust production path for the coding agent in headless mode.

The target is a usable Rust-native command-line agent that can run prompts, execute built-in tools, persist sessions, stream JSON events, and serve a JSONL RPC protocol. This phase intentionally does not build the interactive TUI. It stabilizes the runtime, session, tool, config, and protocol boundaries that the Rust TUI will consume in a later phase.

TypeScript production paths do not need to remain runnable. TypeScript source remains reference material only. Do not add a TypeScript fallback, Node wrapper, N-API bridge, or compatibility layer.

## Goals

- Replace the current Rust smoke-only CLI with a real headless agent entry point.
- Support non-interactive text output for one-shot prompts.
- Support JSONL event output for scripting and test automation.
- Support JSONL RPC mode for embedders and the future Rust TUI bridge.
- Use the Rust AI substrate from Phase 2 for provider, auth, model, and streaming.
- Use the Rust runtime for prompt/tool loops.
- Use Rust session storage for create, continue, resume, and fork flows.
- Use Rust built-in tools for read, write, edit, ls, find, grep, and bash.
- Support text prompt construction from CLI args, stdin, and `@file` references.
- Support system prompt assembly from defaults, explicit flags, appended content, and context files.
- Keep OpenAI as the only live provider required in this phase.
- Keep fake/mock provider support for deterministic tests.
- Keep default tests fully local and token-free.

## Non-Goals

- No Rust interactive TUI.
- No `packages/tui` rewrite in this phase.
- No provider matrix migration beyond OpenAI.
- No image input support.
- No extension or plugin runtime.
- No skill execution runtime.
- No prompt template package/resource system.
- No HTML export.
- No self-update/install-manager behavior.
- No TypeScript API compatibility.
- No TypeScript production fallback.
- No requirement that `npm run check` passes on this branch.
- No real provider calls in default tests.

## Product Boundary

Phase 3 should produce a headless binary that is useful in three contexts:

- Humans running a single coding-agent prompt from a shell.
- Scripts consuming JSONL event output.
- External hosts driving the agent over stdin/stdout JSONL RPC.

The default user experience should be explicit rather than magical. Because the interactive TUI is not available yet, running the binary without a prompt should show help or a clear error instead of entering an incomplete interactive mode.

The command should preserve the CLI domain rule that data goes to stdout and diagnostics go to stderr. Text answers, JSON events, and RPC responses are stdout data. Auth errors, provider errors, parse errors, and debug diagnostics go to stderr unless they are represented as RPC error responses.

## Binary And Crate Shape

`pi-cli` remains the owning crate for the executable, but it should become thin. Most reusable headless behavior should move into one or more library modules or crates so the later Rust TUI can reuse it without shelling out.

Recommended shape:

- `pi-cli`
  - clap argument parsing
  - process exit codes
  - stdout/stderr wiring
  - signal setup
  - delegates to headless command handlers

- `pi-headless` or `pi-cli::headless`
  - print/json/rpc mode orchestration
  - runtime construction
  - prompt input loading
  - session selection and lifecycle
  - output event formatting
  - RPC loop

- `pi-app-config` or expanded `pi-auth-config`
  - app directories
  - auth file loading
  - settings file loading where needed
  - config precedence

- Existing crates to extend:
  - `pi-agent-runtime`
  - `pi-session`
  - `pi-tools`
  - `pi-rpc`
  - `pi-model-resolver`
  - `pi-provider-registry`

The implementation plan can decide whether `pi-headless` and `pi-app-config` should be new crates or focused modules inside existing crates. The design requirement is that `pi-cli/src/main.rs` must not become the long-term application core.

## CLI Modes

Required modes:

- Text mode
  - Run one or more prompts and print final assistant text.
  - Use stdout for final assistant text only.
  - Use stderr for diagnostics and failures.
  - Exit non-zero on provider, auth, session, tool, or argument errors.

- JSON mode
  - Run one or more prompts and print newline-delimited JSON envelopes.
  - Include session header/state metadata before prompt events where useful.
  - Include runtime events as structured JSON.
  - Include a final success or error envelope.
  - Do not mix human diagnostics into stdout.

- RPC mode
  - Read newline-delimited JSON commands from stdin.
  - Write newline-delimited JSON events and responses to stdout.
  - Support request IDs for response correlation.
  - Support at least prompt, get state, abort, and shutdown.
  - Keep one active prompt at a time in this phase.

Suggested user-facing flags:

- `--mode text|json|rpc`
- `--print` as an alias for non-interactive text mode
- `--provider openai`
- `--model <provider/model-or-model-id>`
- `--api-key <key>` only if the open question below decides to support CLI-secret overrides
- `--session <path-or-id>`
- `--session-dir <dir>`
- `--continue`
- `--fork <path-or-id>`
- `--no-session`
- `--system-prompt <text-or-path>`
- `--append-system-prompt <text-or-path>`
- `--no-context-files`
- `--tools <comma-separated-names>`
- `--no-tools`
- `--no-builtin-tools`
- `--cwd <dir>`
- `--stdin` for reading prompt text from stdin

The plan should keep the first implementation narrow. It does not need to reproduce every current TypeScript flag.

## Config And Auth

Configuration precedence:

1. CLI flags
2. Environment variables
3. User config files
4. Built-in defaults

Required environment support:

- `OPENAI_API_KEY`
- `OPENAI_BASE_URL`
- `PI_CODING_AGENT_DIR`
- `PI_CODING_AGENT_SESSION_DIR`

Required file support:

- Auth file under the Rust equivalent of `~/.pi/agent/auth.json`.
- Settings file only for values needed by the headless path.

Live provider calls require a model from CLI, env, or settings. This phase should avoid introducing a hidden live default model that can spend tokens unexpectedly. Mock commands may keep deterministic defaults.

All auth, config, provider, and model errors must redact secrets in display, debug, serialization, and JSON output paths.

## Provider And Model Resolution

OpenAI is the only required live provider in Phase 3.

Required behavior:

- Resolve provider/model from `--provider` and `--model`.
- Accept `provider/model` model strings where useful.
- Validate missing provider, missing model, missing auth, and unsupported capability as typed errors.
- Construct OpenAI provider through the Phase 2 registry/config path.
- Keep mock provider construction separate and impossible to route to the network.

Non-required behavior:

- Remote model listing.
- Full provider matrix.
- Automatic fallback to another provider.
- TypeScript model registry compatibility.

## Session Lifecycle

Phase 3 should make Rust session persistence useful enough for real headless runs.

Required flows:

- Create a new session when no session selector is provided.
- Use `--no-session` for ephemeral runs.
- Open a specific session by path.
- Resolve a session by partial ID within the session directory.
- Continue the latest session with `--continue`.
- Fork a session into a new session with `--fork`.
- Persist user, assistant, tool call, tool result, usage, stop reason, and branch metadata needed by Rust runtime.
- Report session path/id in JSON and RPC state responses.

The storage format can remain Rust-native. It does not need to preserve TypeScript session compatibility. If keeping field names similar is cheap, do so for future migration clarity, but do not add compatibility code only for old TS readers.

## Prompt And Context Assembly

Required prompt inputs:

- Positional prompt text.
- `--stdin` prompt text from stdin.
- `@file` references for UTF-8 text files.

Required system prompt inputs:

- Rust default coding-agent system prompt.
- `--system-prompt`.
- Repeated `--append-system-prompt`.
- Context files discovered from the working directory upward.
- `--no-context-files` to disable context discovery.

Context discovery should support at least:

- `AGENTS.md`
- `CLAUDE.md`

This phase does not need image attachments, prompt templates, or skill loading. If these appear in old TypeScript paths, treat them as later-phase work.

## Tool Execution

Required built-in tools:

- `read`
- `write`
- `edit`
- `ls`
- `find`
- `grep`
- `bash`

Required policy behavior:

- Tool execution is scoped to the selected working directory where applicable.
- `--no-tools` disables all tools.
- `--no-builtin-tools` disables built-ins.
- `--tools` allowlists specific tool names.
- Unknown tool names produce typed CLI errors before the provider call.
- Tool results are emitted as runtime events in JSON and RPC modes.

The current Rust tools may need production hardening:

- command timeout for bash
- output truncation or size caps
- consistent path normalization
- clear errors for paths outside the workspace
- deterministic ordering for directory and search results

Interactive approval prompts are not required because this phase is headless. A later TUI phase can add confirmation flows on top of the same tool policy.

## Runtime Behavior

The runtime should remain provider-agnostic. CLI/RPC code should not know OpenAI wire shapes.

Required runtime behavior:

- Build `ProviderRequest` from active session messages, tool definitions, model, and thinking level where supported.
- Stream assistant text, thinking, tool calls, usage, and stop events.
- Execute tool calls and continue the loop until final stop or max tool iterations.
- Respect abort requests from signals and RPC abort commands.
- Persist events needed to reconstruct the active session.
- Surface provider/tool/session errors as typed runtime errors.

Non-required behavior:

- automatic compaction
- multi-agent orchestration
- extension command hooks
- concurrent prompt execution in one process

## JSON And RPC Protocol

Phase 3 should stabilize a protocol envelope rather than emitting raw internal enum shapes directly.

Recommended JSON mode envelopes:

- `{ "type": "session", ... }`
- `{ "type": "event", "event": ... }`
- `{ "type": "result", ... }`
- `{ "type": "error", ... }`

Recommended RPC commands:

- `prompt`
- `get_state`
- `abort`
- `shutdown`

Recommended RPC outputs:

- `ready`
- `event`
- `response`
- `error`

Protocol rules:

- Each line is one complete JSON value.
- Unknown commands return structured errors.
- Parse errors return structured errors when possible.
- Request IDs are echoed in responses.
- Event ordering must match runtime ordering.
- Secrets are redacted before serialization.
- Internal Rust enum names are not part of the external contract unless explicitly documented.

The existing `pi-rpc` crate can be extended or reshaped. Backward compatibility with the Phase 2 toy protocol is not required.

## Signals And Exit Codes

Required signal behavior:

- `SIGINT` aborts the active provider/tool operation when possible.
- `SIGTERM` exits after cleanup.
- Session writes are flushed before normal exit.

Required exit code behavior:

- `0` on success.
- non-zero on argument, auth, provider, runtime, session, tool, or JSON/RPC setup failure.
- In RPC mode, command-level failures should be sent as response errors without necessarily killing the process.

## Testing Strategy

Default tests must not call real provider APIs or require paid tokens.

Required test groups:

- CLI argument parsing.
- Config precedence.
- Auth file/env loading and redaction.
- Model/provider resolution errors.
- Prompt loading from args, stdin, and `@file`.
- Context file discovery.
- Session create/open/continue/fork/no-session flows.
- Tool allowlist and disable flags.
- Built-in tool execution through the runtime.
- Text mode stdout/stderr separation.
- JSON mode envelope ordering and error shape.
- RPC prompt/get_state/abort/shutdown protocol.
- Signal/abort behavior where testable.
- Mock OpenAI provider integration.
- Regression test that mock mode cannot use network config.

Manual live smoke tests:

- ignored by default
- require `OPENAI_API_KEY`
- require an explicit model, preferably via `PI_OPENAI_SMOKE_MODEL` or a CLI flag
- verify one text prompt and one tool-call prompt
- never print secrets

Required verification commands:

- `cargo fmt --all -- --check`
- `cargo test --workspace`
- `cargo clippy --workspace --all-targets -- -D warnings`

`npm run check` is not required for this phase because the branch intentionally prioritizes Rust production replacement over TypeScript compatibility.

## Performance Expectations

Headless overhead should be small relative to provider latency.

Required checks:

- JSONL output should stream incrementally, not only after the final answer.
- RPC mode should not buffer an entire session before emitting events.
- Tool output should have bounded memory behavior.
- Session append writes should be simple and predictable.
- Mock provider tests should cover long streams without unbounded event assembly where possible.

## Migration Impact

After Phase 3, the Rust branch should have a usable non-interactive coding-agent path. That gives later phases a stable base:

- Phase 4 can add list-models, richer config, export, compaction, and provider expansion.
- Phase 5 can build the Rust TUI on top of the RPC/runtime/session boundaries.
- Later phases can delete or archive TypeScript runtime packages once Rust production parity is reached.

## Acceptance Criteria

Phase 3 is complete when:

- A Rust headless command can run a real OpenAI prompt with an explicit model.
- A Rust headless command can run fully offline against the mock provider.
- Text mode prints only final assistant text to stdout.
- JSON mode emits structured JSONL events and final result/error envelopes.
- RPC mode handles prompt, get state, abort, and shutdown over JSONL.
- Sessions can be created, continued, resumed by path/id, forked, and disabled.
- Built-in Rust tools can be enabled, disabled, and allowlisted.
- Prompt input can be loaded from args, stdin, and UTF-8 `@file` references.
- Context files can be included or disabled.
- Default tests are local and token-free.
- Rust fmt, test, and clippy workspace gates pass.

## Later Phases

- Phase 4: Rust production parity for config, list-models, export, compaction, and additional provider polish.
- Phase 5: Rust TUI foundation using the stabilized runtime/RPC/session boundaries.
- Phase 6: Rust provider matrix migration.
- Phase 7: Rust extension/plugin model.
- Phase 8: delete or archive superseded TypeScript runtime packages.

## Open Questions

1. Should the production binary name become `pi` in Phase 3, or should it stay `pi-cli` until the TUI phase?
2. Should live OpenAI runs require `--model` every time unless settings provide one, or should Phase 3 introduce a built-in default model?
3. Should `--api-key` be supported despite shell-history exposure, or should Phase 3 require env/auth-file credentials only?
4. Should RPC mode be treated as an internal protocol for the future Rust TUI, or as a documented external integration surface from the start?
