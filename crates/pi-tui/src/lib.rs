#![forbid(unsafe_code)]
#![allow(clippy::module_name_repetitions)]

use std::{io::stdout, path::PathBuf, process::ExitCode, time::Duration};

use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use event_loop::{TuiCoreOptions, TuiSession};
use keymap::{Keymap, TuiAction};
use pi_ai_types::model::ThinkingLevel;
use pi_app_config::PathEnv;
use pi_app_core::{
    CoreConfig, CoreConfigOptions, CoreMockArg, CoreProviderArg, PromptRunOptions, SessionSelection,
};
use pi_auth_config::ProcessEnv;
use ratatui::{Terminal, backend::CrosstermBackend};
use terminal::{CrosstermTerminalLifecycle, TerminalGuard};

pub mod app;
pub mod error;
pub mod event_loop;
pub mod input;
pub mod keymap;
pub mod terminal;
pub mod transcript;
pub mod view;

pub use error::TuiError;
pub use pi_app_core::{
    CoreMockArg as TuiMockArg, CoreProviderArg as TuiProviderArg,
    SessionSelection as TuiSessionSelection,
};

#[derive(Debug, Clone)]
pub struct TuiOptions {
    pub cwd: Option<PathBuf>,
    pub session_dir: Option<PathBuf>,
    pub provider: Option<CoreProviderArg>,
    pub mock: Option<CoreMockArg>,
    pub model: Option<String>,
    pub session_selection: SessionSelection,
    pub no_context_files: bool,
    pub no_tools: bool,
    pub no_builtin_tools: bool,
    pub tool_allowlist: Option<Vec<String>>,
    pub system_prompt: Option<String>,
    pub append_system_prompt: Vec<String>,
    pub thinking_level: ThinkingLevel,
}

impl Default for TuiOptions {
    fn default() -> Self {
        Self {
            cwd: None,
            session_dir: None,
            provider: None,
            mock: None,
            model: None,
            session_selection: SessionSelection::New,
            no_context_files: false,
            no_tools: false,
            no_builtin_tools: false,
            tool_allowlist: None,
            system_prompt: None,
            append_system_prompt: Vec::new(),
            thinking_level: ThinkingLevel::Medium,
        }
    }
}

pub async fn main(options: TuiOptions) -> ExitCode {
    if matches!(std::env::var("PI_TUI_TEST_EXIT").as_deref(), Ok("1")) {
        eprintln!("Rust TUI test startup");
        return ExitCode::SUCCESS;
    }

    match run(options).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

/// Runs the Rust TUI.
///
/// # Errors
///
/// Returns config, runtime, terminal, or event-loop errors.
pub async fn run(options: TuiOptions) -> Result<(), TuiError> {
    let core_options = into_core_options(options)?;
    let mut session = TuiSession::start(core_options, &ProcessEnv)?;
    run_terminal_session(&mut session).await
}

fn into_core_options(options: TuiOptions) -> Result<TuiCoreOptions, TuiError> {
    let config = CoreConfig::load(CoreConfigOptions {
        cwd: options.cwd,
        session_dir: options.session_dir,
        path_env: PathEnv::process(),
    })?;

    Ok(TuiCoreOptions {
        config,
        prompt_options: PromptRunOptions {
            provider: options.provider,
            mock: options.mock,
            model: options.model,
            session_selection: options.session_selection,
            no_context_files: options.no_context_files,
            no_tools: options.no_tools,
            no_builtin_tools: options.no_builtin_tools,
            tool_allowlist: options.tool_allowlist,
            system_prompt: options.system_prompt,
            append_system_prompt: options.append_system_prompt,
            thinking_level: options.thinking_level,
        },
    })
}

async fn run_terminal_session(session: &mut TuiSession) -> Result<(), TuiError> {
    let _guard = TerminalGuard::start(CrosstermTerminalLifecycle)?;
    let backend = CrosstermBackend::new(stdout());
    let mut terminal = Terminal::new(backend)?;
    let keymap = Keymap::default();

    loop {
        terminal.draw(|frame| view::render_app(frame, session.app()))?;

        if !event::poll(Duration::from_millis(100))? {
            continue;
        }

        let Event::Key(key) = event::read()? else {
            continue;
        };
        if key.kind == KeyEventKind::Release {
            continue;
        }

        if handle_key(session, &keymap, key).await? {
            break;
        }
    }

    Ok(())
}

async fn handle_key(
    session: &mut TuiSession,
    keymap: &Keymap,
    key: KeyEvent,
) -> Result<bool, TuiError> {
    if let Some(key_id) = key_id(&key) {
        if let Some(action) = keymap.resolve(&key_id) {
            return handle_action(session, action).await;
        }
    }

    if let KeyCode::Char(character) = key.code {
        if !key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
        {
            session.app_mut().input_mut().insert(&character.to_string());
        }
    }

    Ok(false)
}

async fn handle_action(session: &mut TuiSession, action: TuiAction) -> Result<bool, TuiError> {
    match action {
        TuiAction::SubmitPrompt => {
            let prompt = session.app().input().text().to_owned();
            if !prompt.is_empty() {
                session.app_mut().input_mut().clear();
                session.submit_prompt(prompt).await?;
            }
            Ok(false)
        }
        TuiAction::AbortPrompt => {
            session.abort();
            session.app_mut().apply_action(action);
            Ok(false)
        }
        TuiAction::Quit => {
            session.app_mut().apply_action(action);
            Ok(true)
        }
        other => {
            session.app_mut().apply_action(other);
            Ok(false)
        }
    }
}

fn key_id(key: &KeyEvent) -> Option<String> {
    let prefix = modifier_prefix(key.modifiers);
    let key_name = match key.code {
        KeyCode::Enter => "enter".to_owned(),
        KeyCode::Esc => "escape".to_owned(),
        KeyCode::Backspace => "backspace".to_owned(),
        KeyCode::Delete => "delete".to_owned(),
        KeyCode::Left => "left".to_owned(),
        KeyCode::Right => "right".to_owned(),
        KeyCode::Home => "home".to_owned(),
        KeyCode::End => "end".to_owned(),
        KeyCode::Char(character)
            if key
                .modifiers
                .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
        {
            character.to_ascii_lowercase().to_string()
        }
        _ => return None,
    };

    Some(format!("{prefix}{key_name}"))
}

fn modifier_prefix(modifiers: KeyModifiers) -> String {
    let mut prefix = String::new();
    if modifiers.contains(KeyModifiers::CONTROL) {
        prefix.push_str("ctrl+");
    }
    if modifiers.contains(KeyModifiers::ALT) {
        prefix.push_str("alt+");
    }
    if modifiers.contains(KeyModifiers::SHIFT) {
        prefix.push_str("shift+");
    }
    prefix
}
