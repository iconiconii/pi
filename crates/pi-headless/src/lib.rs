#![forbid(unsafe_code)]
#![allow(clippy::module_name_repetitions)]

pub mod args;
pub mod config_check;
pub mod context;
pub mod error;
pub mod io;
pub mod json_output;
pub mod model_output;
pub mod prompt_input;
pub mod rpc_loop;
pub mod runtime_factory;
pub mod session;
pub mod session_control;
pub mod system_prompt;
pub mod text_output;
pub mod tool_policy;

pub use args::{
    Cli, ControlOperation, EntryMode, ExportFormat, MockArg, Mode, ProviderArg, ValidationError,
};
pub use error::HeadlessError;
pub use io::{HeadlessWriter, StdHeadlessWriter};
pub use runtime_factory::{
    ProviderSelection, RuntimeFactory, RuntimeFactoryOptions, select_provider,
    select_provider_from_env,
};
pub use session::{HeadlessSession, SessionSelection, select_session};
pub use tool_policy::ToolPolicy;

use std::{
    ffi::OsString,
    future::Future,
    io::{self as std_io, BufRead, Read, Write},
    path::PathBuf,
    pin::Pin,
    process::ExitCode,
    task::{Context, Poll},
};

use clap::Parser;
use pi_agent_runtime::{AgentRuntime, RuntimeError, RuntimeEvent};
use pi_ai_provider::ProviderClient;
use pi_ai_types::model::ThinkingLevel;
use pi_app_config::{AgentPaths, AuthFile, HeadlessSettings, PathEnv, SettingsFile};
use pi_auth_config::ProcessEnv;
use pi_model_resolver::ModelResolver;
use pi_provider_registry::ProviderRegistry;
use pi_rpc::types::{RpcCompactedResult, RpcTreeRow, RpcTreeRowKind};
use pi_rpc::{RpcActiveAbort, RpcError, RpcPromptResult, RpcRuntime, RpcSessionState};
use pi_session::{SessionStore, SessionTreeEntryType};
use prompt_input::{PromptInput, PromptInputOptions};
use rpc_loop::run_rpc_loop;
use serde_json::json;
use system_prompt::{SystemPromptOptions, build_system_prompt};
use tokio::io::{AsyncBufRead, AsyncRead, AsyncWrite, ReadBuf};

const RPC_PROTOCOL_VERSION: &str = "pi-rpc-v0";

pub async fn main(args: impl IntoIterator<Item = OsString>) -> ExitCode {
    let cli = match Cli::try_parse_from(args) {
        Ok(cli) => cli,
        Err(error) => {
            let exit_code = error.exit_code();
            let _ = error.print();
            return clap_exit_code(exit_code);
        }
    };

    run_cli(cli).await
}

pub async fn run_cli(cli: Cli) -> ExitCode {
    let requested_mode = cli.requested_mode();
    let mode = cli.effective_mode();
    if let Err(error) = cli.validate() {
        if requested_mode == Mode::Json {
            if write_validation_failure(&error.to_string()).is_err() {
                eprintln!("{error}");
            }
        } else {
            eprintln!("{error}");
        }
        return ExitCode::FAILURE;
    }

    match run(cli).await {
        Ok(RunStatus::Success) => ExitCode::SUCCESS,
        Ok(RunStatus::FailureReported) => ExitCode::FAILURE,
        Err(error) => {
            write_top_level_error(mode, &error);
            ExitCode::FAILURE
        }
    }
}

fn clap_exit_code(code: i32) -> ExitCode {
    u8::try_from(code).map_or(ExitCode::FAILURE, ExitCode::from)
}

async fn run(cli: Cli) -> Result<RunStatus, HeadlessError> {
    let mode = cli.effective_mode();
    if let Some(operation) = cli.control_operation() {
        return run_control(&cli, operation, mode);
    }

    let config = RunConfig::load(&cli)?;

    match mode {
        Mode::Text => run_text(cli, config).await,
        Mode::Json => run_json(cli, config).await,
        Mode::Rpc => run_rpc(cli, config).await,
    }
}

fn run_control(
    cli: &Cli,
    operation: ControlOperation,
    mode: Mode,
) -> Result<RunStatus, HeadlessError> {
    match operation {
        ControlOperation::ListModels { search } => run_list_models(search.as_deref(), mode),
        ControlOperation::ConfigCheck => run_config_check(cli, mode),
        ControlOperation::ListSessions => run_list_sessions(cli, mode),
        ControlOperation::ShowSession { selector } => run_show_session(cli, &selector, mode),
        ControlOperation::ExportSession { selector, format } => {
            run_export_session(cli, &selector, format, mode)
        }
    }
}

fn run_list_sessions(cli: &Cli, mode: Mode) -> Result<RunStatus, HeadlessError> {
    let config = RunConfig::load(cli)?;
    let sessions = session_control::load_session_list(&config.session_dir)?;
    let mut writer = StdHeadlessWriter;

    match mode {
        Mode::Text => session_control::write_session_list_text(&mut writer, &sessions)?,
        Mode::Json => session_control::write_session_list_json(&mut writer, &sessions)?,
        Mode::Rpc => {
            return Err(HeadlessError::Io(std_io::Error::new(
                std_io::ErrorKind::InvalidInput,
                "control operations cannot run in rpc mode",
            )));
        }
    }

    Ok(RunStatus::Success)
}

fn run_show_session(cli: &Cli, selector: &str, mode: Mode) -> Result<RunStatus, HeadlessError> {
    let config = RunConfig::load(cli)?;
    let details = session_control::load_session_details(&config.session_dir, selector)?;
    let mut writer = StdHeadlessWriter;

    match mode {
        Mode::Text => session_control::write_session_show_text(&mut writer, &details)?,
        Mode::Json => session_control::write_session_show_json(&mut writer, &details)?,
        Mode::Rpc => {
            return Err(HeadlessError::Io(std_io::Error::new(
                std_io::ErrorKind::InvalidInput,
                "control operations cannot run in rpc mode",
            )));
        }
    }

    Ok(RunStatus::Success)
}

fn run_export_session(
    cli: &Cli,
    selector: &str,
    format: ExportFormat,
    mode: Mode,
) -> Result<RunStatus, HeadlessError> {
    let config = RunConfig::load(cli)?;
    let export = session_control::load_session_export(&config.session_dir, selector)?;
    let mut writer = StdHeadlessWriter;

    match (mode, format) {
        (Mode::Text, ExportFormat::Text) => {
            session_control::write_session_export_text(&mut writer, &export)?;
        }
        (Mode::Text | Mode::Json, ExportFormat::Json) => {
            session_control::write_session_export_json(&mut writer, &export)?;
        }
        (Mode::Json, ExportFormat::Text) => {
            session_control::write_session_export_text_json(&mut writer, &export)?;
        }
        (Mode::Rpc, _) => {
            return Err(HeadlessError::Io(std_io::Error::new(
                std_io::ErrorKind::InvalidInput,
                "control operations cannot run in rpc mode",
            )));
        }
    }

    Ok(RunStatus::Success)
}

fn run_config_check(cli: &Cli, mode: Mode) -> Result<RunStatus, HeadlessError> {
    let cwd = resolve_cwd(cli.cwd.as_ref())?;
    let path_env = PathEnv::process();
    let diagnostics =
        config_check::collect_config_diagnostics(config_check::ConfigDiagnosticsOptions {
            cwd,
            path_env: &path_env,
            auth_env: &ProcessEnv,
        })?;
    let mut writer = StdHeadlessWriter;

    match mode {
        Mode::Text => config_check::write_config_check_text(&mut writer, &diagnostics)?,
        Mode::Json => config_check::write_config_check_json(&mut writer, &diagnostics)?,
        Mode::Rpc => {
            return Err(HeadlessError::Io(std_io::Error::new(
                std_io::ErrorKind::InvalidInput,
                "control operations cannot run in rpc mode",
            )));
        }
    }

    Ok(RunStatus::Success)
}

fn run_list_models(search: Option<&str>, mode: Mode) -> Result<RunStatus, HeadlessError> {
    let mut writer = StdHeadlessWriter;
    let resolver = ModelResolver::new(ProviderRegistry::builtin());
    let models = resolver.list_models();

    match mode {
        Mode::Text => model_output::write_model_list_text(&mut writer, &models, search)?,
        Mode::Json => model_output::write_model_list_json(&mut writer, &models, search)?,
        Mode::Rpc => {
            return Err(HeadlessError::Io(std_io::Error::new(
                std_io::ErrorKind::InvalidInput,
                "control operations cannot run in rpc mode",
            )));
        }
    }

    Ok(RunStatus::Success)
}

async fn run_text(cli: Cli, config: RunConfig) -> Result<RunStatus, HeadlessError> {
    let mut writer = StdHeadlessWriter;
    let prompt = load_prompt(&cli, &config.cwd)?;
    let prepared = prepare_prompt_run(&cli, &config)?;
    let session = select_headless_session(&cli, &config)?;
    let (session_store, _session_path, _is_ephemeral, session_guard) = session.into_parts();
    let _session_guard = session_guard;

    let mut runtime = runtime_from_selection(
        prepared.selection,
        session_store,
        prepared.tools,
        prepared.thinking_level,
        Some(prepared.system_prompt),
        &config,
    )?;
    let events = prompt_with_signal(&mut runtime, prompt.text, |_| Ok(())).await?;

    text_output::write_final_assistant_text(&mut writer, &events)?;
    Ok(RunStatus::Success)
}

async fn run_json(cli: Cli, config: RunConfig) -> Result<RunStatus, HeadlessError> {
    let mut writer = StdHeadlessWriter;
    let prompt = match load_prompt(&cli, &config.cwd) {
        Ok(prompt) => prompt,
        Err(error) => {
            write_json_failure(&mut writer, &error, None)?;
            return Ok(RunStatus::FailureReported);
        }
    };
    let prepared = match prepare_prompt_run(&cli, &config) {
        Ok(prepared) => prepared,
        Err(error) => {
            write_json_failure(&mut writer, &error, None)?;
            return Ok(RunStatus::FailureReported);
        }
    };
    let session = match select_headless_session(&cli, &config) {
        Ok(session) => session,
        Err(error) => {
            write_json_failure(&mut writer, &error, None)?;
            return Ok(RunStatus::FailureReported);
        }
    };
    let (session_store, session_path, is_ephemeral, session_guard) = session.into_parts();
    let session_id = session_store.header().id.clone();
    let _session_guard = session_guard;

    json_output::write_session(
        &mut writer,
        &json_output::JsonSession {
            id: &session_id,
            path: session_path.as_deref(),
            ephemeral: is_ephemeral,
        },
    )?;

    let result = match runtime_from_selection(
        prepared.selection,
        session_store,
        prepared.tools,
        prepared.thinking_level,
        Some(prepared.system_prompt),
        &config,
    ) {
        Ok(mut runtime) => prompt_with_signal(&mut runtime, prompt.text, |event| {
            json_output::write_event(&mut writer, event)
                .map_err(|error| runtime_event_sink_error(&error))
        })
        .await
        .map(|_| ()),
        Err(error) => Err(error),
    };

    match result {
        Ok(()) => json_output::write_result(
            &mut writer,
            &json_output::JsonResult {
                success: true,
                session_id: Some(&session_id),
            },
        )?,
        Err(error) => {
            write_json_failure(&mut writer, &error, Some(&session_id))?;
            return Ok(RunStatus::FailureReported);
        }
    }

    Ok(RunStatus::Success)
}

async fn run_rpc(cli: Cli, config: RunConfig) -> Result<RunStatus, HeadlessError> {
    let prepared = prepare_prompt_run(&cli, &config)?;
    let session = select_headless_session(&cli, &config)?;
    let input = BlockingStdin::new();
    let output = BlockingStdout::new();
    let (session_store, session_path, _is_ephemeral, session_guard) = session.into_parts();
    let _session_guard = session_guard;
    let tool_names = prepared
        .tools
        .iter()
        .map(|tool| tool.name().to_owned())
        .collect::<Vec<_>>();

    let runtime = runtime_from_selection(
        prepared.selection,
        session_store,
        prepared.tools,
        prepared.thinking_level,
        Some(prepared.system_prompt),
        &config,
    )?;
    run_rpc_loop(
        AgentRpcRuntime::new(runtime, session_path, config.cwd.clone(), tool_names),
        input,
        output,
    )
    .await?;

    Ok(RunStatus::Success)
}

fn load_prompt(cli: &Cli, cwd: &std::path::Path) -> Result<PromptInput, HeadlessError> {
    let mut stdin = String::new();
    let stdin = if cli.stdin {
        std_io::stdin().read_to_string(&mut stdin)?;
        Some(stdin.as_str())
    } else {
        None
    };

    PromptInput::load(PromptInputOptions {
        cwd,
        messages: &cli.messages,
        stdin,
    })
}

fn prepare_prompt_run(cli: &Cli, config: &RunConfig) -> Result<PreparedRun, HeadlessError> {
    let selection = select_provider_from_env(
        cli.provider,
        cli.mock,
        cli.model.as_deref(),
        &config.settings,
        &ProcessEnv,
    )?;
    let policy = ToolPolicy {
        no_tools: cli.no_tools,
        no_builtin_tools: cli.no_builtin_tools,
        allowlist: cli.tools.as_deref().map(parse_tool_allowlist),
    };
    let tools = policy.build_tools()?;
    let selected_tool_names = tools
        .iter()
        .map(|tool| tool.name().to_owned())
        .collect::<Vec<_>>();
    let selected_tools = selected_tool_names
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>();
    let context_files = context::load_context_files(&config.cwd, !cli.no_context_files)?;
    let system_prompt = build_system_prompt(SystemPromptOptions {
        cwd: &config.cwd,
        selected_tools: &selected_tools,
        custom_prompt: cli.system_prompt.as_deref(),
        append: &cli.append_system_prompt,
        context_files: &context_files,
    });
    let thinking_level = parse_thinking_level(config.settings.default_thinking_level.as_deref())?;

    Ok(PreparedRun {
        selection,
        tools,
        thinking_level,
        system_prompt,
    })
}

fn runtime_from_selection(
    selection: ProviderSelection,
    session: SessionStore,
    tools: Vec<Box<dyn pi_tools::Tool>>,
    thinking_level: ThinkingLevel,
    system_prompt: Option<String>,
    config: &RunConfig,
) -> Result<AgentRuntime<Box<dyn ProviderClient>>, HeadlessError> {
    RuntimeFactory::new(&ProcessEnv, config.openai_auth_file.clone()).create(
        RuntimeFactoryOptions {
            provider: selection,
            session,
            tools,
            thinking_level,
            system_prompt,
        },
    )
}

fn select_headless_session(
    cli: &Cli,
    config: &RunConfig,
) -> Result<HeadlessSession, HeadlessError> {
    select_session(session_selection(cli), &config.session_dir, &config.cwd)
}

fn session_selection(cli: &Cli) -> SessionSelection {
    if cli.no_session {
        return SessionSelection::NoSession;
    }

    if let Some(selector) = &cli.fork {
        return SessionSelection::Fork(selector.clone());
    }

    if let Some(selector) = &cli.session {
        return SessionSelection::Open(selector.clone());
    }

    if cli.r#continue {
        return SessionSelection::ContinueLatest;
    }

    SessionSelection::New
}

async fn prompt_with_signal<F>(
    runtime: &mut AgentRuntime<Box<dyn ProviderClient>>,
    prompt: String,
    sink: F,
) -> Result<Vec<RuntimeEvent>, HeadlessError>
where
    F: FnMut(&RuntimeEvent) -> Result<(), RuntimeError> + Send,
{
    let abort_handle = runtime.abort_handle();

    tokio::select! {
        result = runtime.prompt_with_event_sink(prompt, sink) => result.map_err(HeadlessError::from),
        signal = tokio::signal::ctrl_c() => {
            if signal.is_ok() {
                abort_handle.abort();
            }
            Err(HeadlessError::Runtime(RuntimeError::Aborted))
        }
    }
}

fn runtime_event_sink_error(error: &HeadlessError) -> RuntimeError {
    RuntimeError::EventSink {
        message: error.to_string(),
    }
}

fn parse_tool_allowlist(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect()
}

fn parse_thinking_level(value: Option<&str>) -> Result<ThinkingLevel, HeadlessError> {
    match value {
        None | Some("medium") => Ok(ThinkingLevel::Medium),
        Some("off") => Ok(ThinkingLevel::Off),
        Some("minimal") => Ok(ThinkingLevel::Minimal),
        Some("low") => Ok(ThinkingLevel::Low),
        Some("high") => Ok(ThinkingLevel::High),
        Some("xhigh") => Ok(ThinkingLevel::Xhigh),
        Some(value) => Err(HeadlessError::Io(std_io::Error::new(
            std_io::ErrorKind::InvalidInput,
            format!("invalid defaultThinkingLevel: {value}"),
        ))),
    }
}

fn write_top_level_error(mode: Mode, error: &HeadlessError) {
    match mode {
        Mode::Json => {
            let mut writer = StdHeadlessWriter;
            if json_output::write_error(&mut writer, error).is_err() {
                eprintln!("{error}");
            }
        }
        Mode::Text | Mode::Rpc => {
            let mut writer = StdHeadlessWriter;
            if text_output::write_error(&mut writer, error).is_err() {
                eprintln!("{error}");
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum RunStatus {
    Success,
    FailureReported,
}

fn write_json_failure(
    writer: &mut impl HeadlessWriter,
    error: &HeadlessError,
    session_id: Option<&str>,
) -> Result<(), HeadlessError> {
    json_output::write_error(writer, error)?;
    json_output::write_result(
        writer,
        &json_output::JsonResult {
            success: false,
            session_id,
        },
    )
}

fn write_validation_failure(message: &str) -> Result<(), HeadlessError> {
    let mut writer = StdHeadlessWriter;
    write_json_value(
        &mut writer,
        &json!({
            "type": "error",
            "message": message,
            "code": "validation",
        }),
    )?;
    write_json_value(
        &mut writer,
        &json!({
            "type": "result",
            "success": false,
        }),
    )
}

fn write_json_value(
    writer: &mut impl HeadlessWriter,
    value: &serde_json::Value,
) -> Result<(), HeadlessError> {
    let mut line = serde_json::to_vec(value)?;
    line.push(b'\n');
    writer.stdout(&line)?;
    Ok(())
}

struct PreparedRun {
    selection: ProviderSelection,
    tools: Vec<Box<dyn pi_tools::Tool>>,
    thinking_level: ThinkingLevel,
    system_prompt: String,
}

#[derive(Debug)]
struct RunConfig {
    cwd: PathBuf,
    settings: HeadlessSettings,
    session_dir: PathBuf,
    openai_auth_file: Option<pi_auth_config::OpenAiAuthFileEntry>,
}

impl RunConfig {
    fn load(cli: &Cli) -> Result<Self, HeadlessError> {
        let cwd = resolve_cwd(cli.cwd.as_ref())?;
        let path_env = PathEnv::process();
        let paths = AgentPaths::from_env(&path_env).map_err(|error| app_config_error(&error))?;
        let settings_file =
            SettingsFile::load(paths.settings_path()).map_err(|error| app_config_error(&error))?;
        let auth_file =
            AuthFile::load(paths.auth_path()).map_err(|error| app_config_error(&error))?;
        let session_dir = cli
            .session_dir
            .clone()
            .or_else(|| settings_file.headless.session_dir.clone())
            .unwrap_or_else(|| paths.sessions_dir().to_path_buf());

        Ok(Self {
            cwd,
            settings: settings_file.headless,
            session_dir,
            openai_auth_file: auth_file.into_openai(),
        })
    }
}

fn resolve_cwd(path: Option<&PathBuf>) -> Result<PathBuf, HeadlessError> {
    let cwd = match path {
        Some(path) if path.is_absolute() => path.clone(),
        Some(path) => std::env::current_dir()?.join(path),
        None => std::env::current_dir()?,
    };

    Ok(cwd.canonicalize()?)
}

fn app_config_error(error: &pi_app_config::AppConfigError) -> HeadlessError {
    HeadlessError::Io(std_io::Error::other(error.to_string()))
}

struct BlockingStdin {
    inner: std_io::BufReader<std_io::Stdin>,
}

impl BlockingStdin {
    fn new() -> Self {
        Self {
            inner: std_io::BufReader::new(std_io::stdin()),
        }
    }
}

impl AsyncRead for BlockingStdin {
    fn poll_read(
        mut self: Pin<&mut Self>,
        _cx: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<std_io::Result<()>> {
        let unfilled = buffer.initialize_unfilled();
        match self.inner.read(unfilled) {
            Ok(count) => {
                buffer.advance(count);
                Poll::Ready(Ok(()))
            }
            Err(error) => Poll::Ready(Err(error)),
        }
    }
}

impl AsyncBufRead for BlockingStdin {
    fn poll_fill_buf(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<std_io::Result<&[u8]>> {
        let this = self.get_mut();
        Poll::Ready(this.inner.fill_buf())
    }

    fn consume(mut self: Pin<&mut Self>, amount: usize) {
        self.inner.consume(amount);
    }
}

struct BlockingStdout {
    inner: std_io::Stdout,
}

impl BlockingStdout {
    fn new() -> Self {
        Self {
            inner: std_io::stdout(),
        }
    }
}

impl AsyncWrite for BlockingStdout {
    fn poll_write(
        mut self: Pin<&mut Self>,
        _cx: &mut Context<'_>,
        buffer: &[u8],
    ) -> Poll<std_io::Result<usize>> {
        Poll::Ready(self.inner.write(buffer))
    }

    fn poll_flush(mut self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<std_io::Result<()>> {
        Poll::Ready(self.inner.flush())
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<std_io::Result<()>> {
        Poll::Ready(self.inner.flush())
    }
}

struct AgentRpcRuntime {
    runtime: AgentRuntime<Box<dyn ProviderClient>>,
    session_path: Option<PathBuf>,
    cwd: PathBuf,
    tool_names: Vec<String>,
    active_prompt: bool,
}

impl AgentRpcRuntime {
    fn new(
        runtime: AgentRuntime<Box<dyn ProviderClient>>,
        session_path: Option<PathBuf>,
        cwd: PathBuf,
        tool_names: Vec<String>,
    ) -> Self {
        Self {
            runtime,
            session_path,
            cwd,
            tool_names,
            active_prompt: false,
        }
    }
}

impl RpcRuntime for AgentRpcRuntime {
    fn prompt<'life0, 'async_trait, F>(
        &'life0 mut self,
        message: String,
        mut sink: F,
    ) -> Pin<Box<dyn Future<Output = Result<RpcPromptResult, RpcError>> + 'async_trait>>
    where
        F: FnMut(RuntimeEvent) -> Result<(), RpcError> + Send + 'async_trait,
        'life0: 'async_trait,
        Self: 'async_trait,
    {
        Box::pin(async move {
            self.active_prompt = true;
            let result = self
                .runtime
                .prompt_with_event_sink(message, |event| {
                    sink(event.clone()).map_err(|error| rpc_sink_error(&error))
                })
                .await;
            self.active_prompt = false;
            result.map_err(|error| rpc_error_from_runtime(&error))?;

            Ok(RpcPromptResult {
                session_id: self.runtime.session().header().id.clone(),
            })
        })
    }

    fn state<'life0, 'async_trait>(
        &'life0 self,
    ) -> Pin<Box<dyn Future<Output = Result<RpcSessionState, RpcError>> + 'async_trait>>
    where
        'life0: 'async_trait,
        Self: Sync + 'async_trait,
    {
        Box::pin(async move {
            let model = self.runtime.model().clone();
            Ok(RpcSessionState {
                session_id: self.runtime.session().header().id.clone(),
                model: model.clone(),
                thinking_level: self.runtime.thinking_level(),
                message_count: self
                    .runtime
                    .session()
                    .active_messages()
                    .map_err(|error| rpc_error_from_session(&error))?
                    .len(),
                protocol_version: Some(RPC_PROTOCOL_VERSION.into()),
                session_path: self
                    .session_path
                    .as_ref()
                    .map(|path| path.to_string_lossy().into_owned()),
                cwd: Some(self.cwd.to_string_lossy().into_owned()),
                provider_id: Some(model.provider.0),
                model_id: Some(model.id),
                tool_names: self.tool_names.clone(),
                active_prompt: Some(self.active_prompt),
            })
        })
    }

    fn abort<'life0, 'async_trait>(
        &'life0 mut self,
    ) -> Pin<Box<dyn Future<Output = Result<(), RpcError>> + 'async_trait>>
    where
        'life0: 'async_trait,
        Self: 'async_trait,
    {
        Box::pin(async move {
            if self.active_prompt {
                self.runtime.abort();
            }
            Ok(())
        })
    }

    fn active_abort(&self) -> Option<RpcActiveAbort> {
        let abort_handle = self.runtime.abort_handle();
        Some(RpcActiveAbort::new(move || abort_handle.abort()))
    }

    fn tree<'life0, 'async_trait>(
        &'life0 self,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<RpcTreeRow>, RpcError>> + 'async_trait>>
    where
        'life0: 'async_trait,
        Self: Sync + 'async_trait,
    {
        Box::pin(async move {
            let tree = self
                .runtime
                .session()
                .session_tree()
                .map_err(|error| rpc_error_from_session(&error))?;
            Ok(flatten_rpc_tree(tree))
        })
    }

    fn switch_leaf<'life0, 'async_trait>(
        &'life0 mut self,
        entry_id: String,
    ) -> Pin<Box<dyn Future<Output = Result<(), RpcError>> + 'async_trait>>
    where
        'life0: 'async_trait,
        Self: 'async_trait,
    {
        Box::pin(async move {
            self.runtime
                .session_mut()
                .switch_leaf(&entry_id)
                .map_err(|error| rpc_error_from_session(&error))?;
            Ok(())
        })
    }

    fn compact<'life0, 'async_trait>(
        &'life0 mut self,
        _instructions: Option<String>,
    ) -> Pin<Box<dyn Future<Output = Result<RpcCompactedResult, RpcError>> + 'async_trait>>
    where
        'life0: 'async_trait,
        Self: 'async_trait,
    {
        Box::pin(async move {
            Err(RpcError::coded(
                "compact is not supported by the headless runtime yet",
                "not_supported",
            ))
        })
    }
}

fn flatten_rpc_tree(tree: pi_session::SessionTree) -> Vec<RpcTreeRow> {
    let nodes = tree
        .nodes
        .into_iter()
        .map(|node| (node.entry_id.clone(), node))
        .collect::<std::collections::HashMap<_, _>>();
    let mut rows = Vec::with_capacity(nodes.len());
    let mut stack = tree
        .roots
        .into_iter()
        .rev()
        .map(|entry_id| (entry_id, 0usize))
        .collect::<Vec<_>>();

    while let Some((entry_id, depth)) = stack.pop() {
        let Some(node) = nodes.get(&entry_id) else {
            continue;
        };

        rows.push(RpcTreeRow {
            entry_id: node.entry_id.clone(),
            parent_id: node.parent_id.clone(),
            depth,
            kind: rpc_tree_row_kind(node.entry_type),
            label: node.label.clone(),
            timestamp: node.timestamp.clone(),
            on_active_path: node.on_active_path,
        });

        for child_id in node.children.iter().rev() {
            stack.push((child_id.clone(), depth + 1));
        }
    }

    rows
}

const fn rpc_tree_row_kind(kind: SessionTreeEntryType) -> RpcTreeRowKind {
    match kind {
        SessionTreeEntryType::Message => RpcTreeRowKind::Message,
        SessionTreeEntryType::Compaction => RpcTreeRowKind::Compaction,
        SessionTreeEntryType::BranchSummary => RpcTreeRowKind::BranchSummary,
        SessionTreeEntryType::Label => RpcTreeRowKind::Label,
        SessionTreeEntryType::ModelChange => RpcTreeRowKind::ModelChange,
        SessionTreeEntryType::ThinkingLevelChange => RpcTreeRowKind::ThinkingLevelChange,
        SessionTreeEntryType::SessionInfo => RpcTreeRowKind::SessionInfo,
        SessionTreeEntryType::Custom => RpcTreeRowKind::Custom,
        SessionTreeEntryType::CustomMessage => RpcTreeRowKind::CustomMessage,
    }
}

fn rpc_sink_error(error: &RpcError) -> RuntimeError {
    RuntimeError::EventSink {
        message: error.to_string(),
    }
}

fn rpc_error_from_runtime(error: &RuntimeError) -> RpcError {
    let code = match error {
        RuntimeError::Session(_) => "runtime_session",
        RuntimeError::Provider(error) => error.kind(),
        RuntimeError::EventSink { .. } => "runtime_event_sink",
        RuntimeError::MaxToolIterations { .. } => "max_tool_iterations",
        RuntimeError::Aborted => "aborted",
    };

    RpcError::coded(error.to_string(), code)
}

fn rpc_error_from_session(error: &pi_session::SessionError) -> RpcError {
    RpcError::coded(error.to_string(), "session")
}
