#![forbid(unsafe_code)]

use std::{
    io::{self, Write},
    process::ExitCode,
};

use clap::{ArgGroup, Args, Parser, Subcommand, ValueEnum};
use pi_agent_runtime::{AgentRuntime, RuntimeError, RuntimeEvent};
use pi_ai_test_support::{FakeProvider, FakeStep};
use pi_ai_types::{
    model::{ModelId, ProviderId},
    stream::StopReason,
};
use pi_auth_config::{AuthConfigError, OpenAiAuth, ProcessEnv};
use pi_provider_openai::OpenAiProvider;
use pi_session::{SessionError, SessionHeader, SessionStore};

#[derive(Debug, Parser)]
#[command(name = "pi-cli")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    Smoke(SmokeArgs),
}

#[derive(Debug, Args)]
#[command(group(
    ArgGroup::new("source")
        .required(true)
        .args(["mock", "provider"])
))]
struct SmokeArgs {
    #[arg(long, value_enum)]
    mock: Option<MockProvider>,

    #[arg(long, value_enum, requires = "model")]
    provider: Option<LiveProvider>,

    #[arg(long, requires = "provider", conflicts_with = "mock")]
    model: Option<String>,

    #[arg(long)]
    prompt: String,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, ValueEnum)]
enum MockProvider {
    #[value(name = "openai-text")]
    OpenAiText,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, ValueEnum)]
enum LiveProvider {
    #[value(name = "openai")]
    OpenAi,
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    let cli = Cli::parse();

    match run(cli).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

async fn run(cli: Cli) -> Result<(), CliError> {
    match cli.command {
        Command::Smoke(args) => run_smoke(args).await,
    }
}

async fn run_smoke(args: SmokeArgs) -> Result<(), CliError> {
    match (args.mock, args.provider) {
        (Some(MockProvider::OpenAiText), None) => run_mock_openai_text(args.prompt).await,
        (None, Some(LiveProvider::OpenAi)) => {
            let Some(model) = args.model else {
                return Err(CliError::MissingModel);
            };
            run_openai(model, args.prompt).await
        }
        _ => Err(CliError::InvalidProviderSelection),
    }
}

async fn run_mock_openai_text(prompt: String) -> Result<(), CliError> {
    let (_temp_dir, session) = create_temp_session()?;
    let provider = FakeProvider::new(vec![
        FakeStep::Text(prompt.clone()),
        FakeStep::Stop(StopReason::Stop),
    ]);
    let model = model_id("openai-text", "openai-text");
    let mut runtime = AgentRuntime::with_api(provider, session, model, Vec::new(), "openai-text");

    let events = runtime.prompt(prompt).await?;
    write_events(&events)
}

async fn run_openai(model: String, prompt: String) -> Result<(), CliError> {
    let auth = OpenAiAuth::from_env(&ProcessEnv)?;
    let (_temp_dir, session) = create_temp_session()?;
    let provider = OpenAiProvider::new(auth);
    let model = model_id("openai", model);
    let mut runtime = AgentRuntime::with_api(provider, session, model, Vec::new(), "openai");

    let events = runtime.prompt(prompt).await?;
    write_events(&events)
}

fn write_events(events: &[RuntimeEvent]) -> Result<(), CliError> {
    let stdout = io::stdout();
    let mut stdout = stdout.lock();

    for event in events {
        serde_json::to_writer(&mut stdout, event)?;
        stdout.write_all(b"\n")?;
    }

    Ok(())
}

fn create_temp_session() -> Result<(tempfile::TempDir, SessionStore), CliError> {
    let temp_dir = tempfile::tempdir()?;
    let path = temp_dir.path().join("session.jsonl");
    let cwd = std::env::current_dir()?.to_string_lossy().into_owned();
    let session = SessionStore::create(
        path,
        SessionHeader {
            version: Some(2),
            id: "pi-cli-smoke".into(),
            timestamp: "1970-01-01T00:00:00.000Z".into(),
            cwd,
            parent_session: None,
        },
    )?;

    Ok((temp_dir, session))
}

fn model_id(provider: impl Into<String>, id: impl Into<String>) -> ModelId {
    ModelId {
        provider: ProviderId(provider.into()),
        id: id.into(),
    }
}

#[derive(Debug, thiserror::Error)]
enum CliError {
    #[error("{0}")]
    Auth(#[from] AuthConfigError),
    #[error("invalid smoke provider selection")]
    InvalidProviderSelection,
    #[error("missing --model for live provider")]
    MissingModel,
    #[error("{0}")]
    Runtime(#[from] RuntimeError),
    #[error("{0}")]
    Session(#[from] SessionError),
    #[error("{0}")]
    Io(#[from] io::Error),
    #[error("failed to serialize runtime event: {0}")]
    Json(#[from] serde_json::Error),
}
