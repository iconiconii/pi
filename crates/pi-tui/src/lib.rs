#![forbid(unsafe_code)]
#![allow(clippy::module_name_repetitions)]

use std::{io::stdout, path::PathBuf, process::ExitCode, time::Duration};

use app::{AppCommand, SelectorKind};
use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use event_loop::{TuiCoreOptions, TuiSession};
use keymap::{Keymap, KeymapMode, TuiAction};
use pi_ai_types::model::ThinkingLevel;
use pi_app_config::PathEnv;
use pi_app_core::{
    CoreConfig, CoreConfigOptions, CoreMockArg, CoreProviderArg, PromptRunOptions, SessionSelection,
};
use pi_auth_config::{EnvProvider, ProcessEnv};
use ratatui::{Terminal, backend::CrosstermBackend};
use runtime_task::RuntimeTaskMessage;
use terminal::{CrosstermTerminalLifecycle, TerminalGuard};
use tokio::sync::mpsc;

pub mod app;
pub mod auth_setup;
pub mod error;
pub mod event_loop;
pub mod input;
pub mod keymap;
pub mod runtime_task;
pub mod selector;
pub mod slash;
pub mod terminal;
pub mod transcript;
pub mod tree_view;
pub mod view;
pub mod viewport;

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

    let (runtime_tx, mut runtime_rx) = mpsc::unbounded_channel::<RuntimeTaskMessage>();
    let mut tick = tokio::time::interval(Duration::from_millis(33));
    let mut dirty = true;
    let mut pending_exit = false;

    loop {
        if dirty {
            terminal.draw(|frame| view::render_app(frame, session.app()))?;
            dirty = false;
        }

        tokio::select! {
            Some(message) = runtime_rx.recv() => {
                let is_terminal = matches!(
                    message,
                    RuntimeTaskMessage::Finished { .. }
                        | RuntimeTaskMessage::CompactionFinished { .. }
                        | RuntimeTaskMessage::Crashed { .. }
                );
                session.handle_runtime_message(message);
                if is_terminal && pending_exit {
                    break;
                }
                dirty = true;
            }
            _ = tick.tick() => {
                while event::poll(Duration::from_millis(0))? {
                    let ev = event::read()?;
                    match ev {
                        Event::Key(key) if key.kind != KeyEventKind::Release => {
                            if handle_key(session, &keymap, key, &runtime_tx, &mut pending_exit)
                                && !session.is_running()
                            {
                                return Ok(());
                                // running: abort and set pending_exit
                            }
                            dirty = true;
                        }
                        Event::Resize(..) => {
                            dirty = true;
                        }
                        _ => {}
                    }
                }
            }
        }

        if pending_exit && !session.is_running() {
            break;
        }
    }

    Ok(())
}

fn handle_key(
    session: &mut TuiSession,
    keymap: &Keymap,
    key: KeyEvent,
    runtime_tx: &mpsc::UnboundedSender<RuntimeTaskMessage>,
    pending_exit: &mut bool,
) -> bool {
    let mode = if session
        .app()
        .auth_setup_overlay()
        .is_some_and(|overlay| overlay.secret_input().is_some())
    {
        KeymapMode::AuthEntry
    } else if session.app().selector_overlay().is_some()
        || session.app().tree_selector_overlay().is_some()
        || session.app().auth_setup_overlay().is_some()
    {
        KeymapMode::Selector
    } else {
        KeymapMode::Normal
    };

    if let Some(key_id) = key_id(&key) {
        if let Some(action) = keymap.resolve_in_mode(&key_id, mode) {
            return handle_action(session, action, runtime_tx, pending_exit);
        }
    }

    if let KeyCode::Char(character) = key.code {
        if !key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
        {
            if mode == KeymapMode::AuthEntry {
                session.app_mut().push_auth_secret_char(character);
            } else if mode == KeymapMode::Selector {
                session.app_mut().push_selector_query_char(character);
            } else {
                session.app_mut().input_mut().insert(&character.to_string());
            }
        }
    }

    false
}

fn handle_action(
    session: &mut TuiSession,
    action: TuiAction,
    runtime_tx: &mpsc::UnboundedSender<RuntimeTaskMessage>,
    pending_exit: &mut bool,
) -> bool {
    handle_action_with_env(session, action, runtime_tx, pending_exit, &ProcessEnv)
}

fn handle_action_with_env(
    session: &mut TuiSession,
    action: TuiAction,
    runtime_tx: &mpsc::UnboundedSender<RuntimeTaskMessage>,
    pending_exit: &mut bool,
    env: &impl EnvProvider,
) -> bool {
    match action {
        TuiAction::SubmitPrompt => {
            match session.submit_input(runtime_tx.clone(), env) {
                Ok(()) | Err(TuiError::BusyPrompt) => {}
                Err(error) => session.app_mut().fail_prompt(error.to_string()),
            }
            false
        }
        TuiAction::AbortPrompt => {
            session.abort();
            false
        }
        TuiAction::Quit => {
            if session.is_running() {
                session.abort();
                *pending_exit = true;
                false
            } else {
                let _ = session.app_mut().apply_action(action);
                true
            }
        }
        TuiAction::OpenSessionSelector => {
            if let Err(error) = session.open_session_selector() {
                session.app_mut().fail_prompt(error.to_string());
            }
            false
        }
        TuiAction::OpenModelSelector => {
            if let Err(error) = session.open_model_selector(env) {
                session.app_mut().fail_prompt(error.to_string());
            }
            false
        }
        TuiAction::OpenLogin => {
            match session.open_login_selector(env) {
                Ok(()) | Err(TuiError::BusyPrompt) => {}
                Err(error) => session.app_mut().fail_prompt(error.to_string()),
            }
            false
        }
        TuiAction::OpenLogout => {
            match session.open_logout_selector(env) {
                Ok(()) | Err(TuiError::BusyPrompt) => {}
                Err(error) => session.app_mut().fail_prompt(error.to_string()),
            }
            false
        }
        TuiAction::SelectorConfirm => {
            if session.app().auth_setup_overlay().is_some() {
                handle_auth_selector_confirm(session, env);
            } else {
                handle_selector_confirm(session, env);
            }
            false
        }
        TuiAction::AuthSubmit => {
            handle_auth_submit(session, env);
            false
        }
        other => {
            let _ = session.app_mut().apply_action(other);
            false
        }
    }
}

fn handle_auth_selector_confirm(session: &mut TuiSession, env: &impl EnvProvider) {
    let Some(overlay) = session.app().auth_setup_overlay() else {
        return;
    };
    let Some(provider_id) = session.app().selected_auth_provider_id() else {
        return;
    };

    match overlay {
        auth_setup::AuthSetupOverlay::ProviderSelector(_) => {
            match session.begin_api_key_entry(provider_id) {
                Ok(()) | Err(TuiError::BusyPrompt) => {}
                Err(error) => session.app_mut().fail_prompt(error.to_string()),
            }
        }
        auth_setup::AuthSetupOverlay::LogoutSelector(_) => {
            match session.confirm_logout(provider_id, env) {
                Ok(()) | Err(TuiError::BusyPrompt) => {}
                Err(error) => session.app_mut().fail_prompt(error.to_string()),
            }
        }
        auth_setup::AuthSetupOverlay::ApiKeyEntry { .. } => {}
    }
}

fn handle_auth_submit(session: &mut TuiSession, env: &impl EnvProvider) {
    let Some(AppCommand::SubmitApiKey {
        provider_id,
        api_key,
    }) = session.app_mut().apply_action(TuiAction::AuthSubmit)
    else {
        return;
    };

    match session.submit_api_key(provider_id, api_key, env) {
        Ok(()) | Err(TuiError::BusyPrompt) => {}
        Err(error) => session.app_mut().fail_prompt(error.to_string()),
    }
}

fn handle_selector_confirm(session: &mut TuiSession, env: &impl EnvProvider) {
    let command = if session.app().tree_selector_overlay().is_some() {
        session.app_mut().apply_action(TuiAction::SelectorConfirm)
    } else {
        session.app().selected_selector_command()
    };
    let Some(command) = command else {
        return;
    };

    match command {
        AppCommand::ConfirmSelector {
            kind: SelectorKind::Session,
            value,
        } => match session.confirm_session_selection(value, env) {
            Ok(()) | Err(TuiError::BusyPrompt) => {}
            Err(error) => session.app_mut().fail_prompt(error.to_string()),
        },
        AppCommand::ConfirmSelector {
            kind: SelectorKind::Model,
            value,
        } => match session.confirm_model_selection(value, env) {
            Ok(()) | Err(TuiError::BusyPrompt) => {}
            Err(error) => session.app_mut().fail_prompt(error.to_string()),
        },
        AppCommand::SwitchTreeEntry { entry_id } => match session.switch_tree_entry(entry_id) {
            Ok(()) | Err(TuiError::BusyPrompt) => {}
            Err(error) => session.app_mut().fail_prompt(error.to_string()),
        },
        AppCommand::ForkFromTreeEntry { entry_id } => {
            match session.fork_tree_entry(entry_id, env) {
                Ok(()) | Err(TuiError::BusyPrompt) => {}
                Err(error) => session.app_mut().fail_prompt(error.to_string()),
            }
        }
        AppCommand::SubmitPrompt { .. }
        | AppCommand::AbortPrompt
        | AppCommand::Quit
        | AppCommand::OpenLogin
        | AppCommand::OpenLogout
        | AppCommand::OpenSessionSelector
        | AppCommand::OpenModelSelector
        | AppCommand::OpenTree
        | AppCommand::OpenForkTree
        | AppCommand::StartNewSession
        | AppCommand::NameSession { .. }
        | AppCommand::OpenResumeSelector
        | AppCommand::CancelSelector { .. }
        | AppCommand::CancelTreeSelector { .. }
        | AppCommand::ConfirmLoginProvider { .. }
        | AppCommand::SubmitApiKey { .. }
        | AppCommand::ConfirmLogoutProvider { .. }
        | AppCommand::CancelAuthSetup => {}
    }
}

fn key_id(key: &KeyEvent) -> Option<String> {
    let prefix = modifier_prefix(key.modifiers);
    let key_name = match key.code {
        KeyCode::Enter => "enter".to_owned(),
        KeyCode::Esc => "escape".to_owned(),
        KeyCode::Backspace => "backspace".to_owned(),
        KeyCode::Delete => "delete".to_owned(),
        KeyCode::Up => "up".to_owned(),
        KeyCode::Down => "down".to_owned(),
        KeyCode::Left => "left".to_owned(),
        KeyCode::Right => "right".to_owned(),
        KeyCode::PageUp => "pageup".to_owned(),
        KeyCode::PageDown => "pagedown".to_owned(),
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

#[cfg(test)]
mod tests {
    use std::{collections::BTreeMap, fs, path::PathBuf};

    use pi_app_config::PathEnv;
    use pi_app_core::{
        CoreConfig, CoreConfigOptions, CoreMockArg, CoreProviderArg, PromptRunOptions,
        SessionSelection, SessionTreeMode,
    };
    use tempfile::TempDir;
    use tokio::sync::mpsc;

    use super::*;
    use crate::auth_setup::{AuthSetupMode, AuthSetupOverlay};

    #[test]
    fn action_open_login_opens_provider_selector() {
        let fixture = CoreFixture::new();
        let mut session = fixture.make_session();
        let (runtime_tx, _rx) = mpsc::unbounded_channel();
        let mut pending_exit = false;
        let env = BTreeMap::<String, String>::new();

        let should_exit = handle_action_with_env(
            &mut session,
            TuiAction::OpenLogin,
            &runtime_tx,
            &mut pending_exit,
            &env,
        );

        assert!(!should_exit);
        assert!(matches!(
            session.app().auth_setup_overlay(),
            Some(AuthSetupOverlay::ProviderSelector(_))
        ));
    }

    #[test]
    fn action_confirm_login_provider_opens_api_key_entry_without_writing_files() {
        let fixture = CoreFixture::new();
        let mut session = fixture.make_session();
        let (runtime_tx, _rx) = mpsc::unbounded_channel();
        let mut pending_exit = false;
        let env = BTreeMap::<String, String>::new();

        handle_action_with_env(
            &mut session,
            TuiAction::OpenLogin,
            &runtime_tx,
            &mut pending_exit,
            &env,
        );
        handle_action_with_env(
            &mut session,
            TuiAction::SelectorConfirm,
            &runtime_tx,
            &mut pending_exit,
            &env,
        );

        assert!(matches!(
            session
                .app()
                .auth_setup_overlay()
                .map(AuthSetupOverlay::mode),
            Some(AuthSetupMode::ApiKeyEntry { .. })
        ));
        assert!(!fixture.auth_path().exists());
        assert!(!fixture.settings_path().exists());
    }

    #[test]
    fn action_auth_submit_writes_auth_settings_and_closes_overlay() {
        let fixture = CoreFixture::new();
        let mut session = fixture.make_session();
        let (runtime_tx, _rx) = mpsc::unbounded_channel();
        let mut pending_exit = false;
        let env = BTreeMap::<String, String>::new();

        handle_action_with_env(
            &mut session,
            TuiAction::OpenLogin,
            &runtime_tx,
            &mut pending_exit,
            &env,
        );
        handle_action_with_env(
            &mut session,
            TuiAction::SelectorConfirm,
            &runtime_tx,
            &mut pending_exit,
            &env,
        );
        for character in "test-lib-submit-key".chars() {
            session.app_mut().push_auth_secret_char(character);
        }
        handle_action_with_env(
            &mut session,
            TuiAction::AuthSubmit,
            &runtime_tx,
            &mut pending_exit,
            &env,
        );

        assert!(session.app().auth_setup_overlay().is_none());
        assert_eq!(
            read_json(fixture.auth_path())["openai"]["key"],
            "test-lib-submit-key"
        );
        let settings = read_json(fixture.settings_path());
        assert_eq!(settings["defaultProvider"], "openai");
        assert_eq!(settings["defaultModel"], "gpt-5");
    }

    #[tokio::test]
    async fn busy_action_auth_submit_keeps_api_key_overlay_and_does_not_write_files() {
        let fixture = CoreFixture::new();
        let mut session = fixture.make_session();
        let (runtime_tx, _rx) = mpsc::unbounded_channel();
        let mut pending_exit = false;
        let env = BTreeMap::<String, String>::new();

        session
            .begin_api_key_entry("openai")
            .expect("api key entry should open");
        for character in "test-lib-busy-submit-key".chars() {
            session.app_mut().push_auth_secret_char(character);
        }
        session
            .submit_prompt("running".to_owned(), runtime_tx.clone())
            .expect("prompt should start");

        handle_action_with_env(
            &mut session,
            TuiAction::AuthSubmit,
            &runtime_tx,
            &mut pending_exit,
            &env,
        );

        assert!(matches!(
            session
                .app()
                .auth_setup_overlay()
                .map(AuthSetupOverlay::mode),
            Some(AuthSetupMode::ApiKeyEntry { .. })
        ));
        assert!(!fixture.auth_path().exists());
        assert!(!fixture.settings_path().exists());
    }

    #[test]
    fn action_logout_confirm_removes_stored_auth() {
        let fixture = CoreFixture::new();
        fs::write(
            fixture.auth_path(),
            r#"{"openai":{"type":"api_key","key":"test-stored-key"}}"#,
        )
        .expect("seed auth");
        let mut session = fixture.make_session();
        let (runtime_tx, _rx) = mpsc::unbounded_channel();
        let mut pending_exit = false;
        let env = BTreeMap::<String, String>::new();

        handle_action_with_env(
            &mut session,
            TuiAction::OpenLogout,
            &runtime_tx,
            &mut pending_exit,
            &env,
        );
        handle_action_with_env(
            &mut session,
            TuiAction::SelectorConfirm,
            &runtime_tx,
            &mut pending_exit,
            &env,
        );

        assert!(session.app().auth_setup_overlay().is_none());
        assert!(read_json(fixture.auth_path()).get("openai").is_none());
    }

    #[tokio::test]
    async fn busy_action_logout_confirm_keeps_overlay_and_does_not_write_files() {
        let fixture = CoreFixture::new();
        fs::write(
            fixture.auth_path(),
            r#"{"openai":{"type":"api_key","key":"test-stored-key"}}"#,
        )
        .expect("seed auth");
        let auth_before = fs::read_to_string(fixture.auth_path()).expect("read auth");
        let mut session = fixture.make_session();
        let (runtime_tx, _rx) = mpsc::unbounded_channel();
        let mut pending_exit = false;
        let env = BTreeMap::<String, String>::new();

        handle_action_with_env(
            &mut session,
            TuiAction::OpenLogout,
            &runtime_tx,
            &mut pending_exit,
            &env,
        );
        session
            .submit_prompt("running".to_owned(), runtime_tx.clone())
            .expect("prompt should start");
        handle_action_with_env(
            &mut session,
            TuiAction::SelectorConfirm,
            &runtime_tx,
            &mut pending_exit,
            &env,
        );

        assert!(matches!(
            session.app().auth_setup_overlay(),
            Some(AuthSetupOverlay::LogoutSelector(_))
        ));
        assert_eq!(
            fs::read_to_string(fixture.auth_path()).expect("read auth"),
            auth_before
        );
    }

    #[test]
    fn submit_prompt_error_renders_guidance_and_keeps_input() {
        let fixture = CoreFixture::new();
        fixture.write_openai_auth_file("test-stored-key", "http://127.0.0.1:1/v1");
        let mut session = fixture.make_live_session(&BTreeMap::<String, String>::new());
        let env = BTreeMap::<String, String>::new();
        session
            .confirm_logout("openai", &env)
            .expect("logout should block missing auth");
        session.app_mut().input_mut().insert("after logout");
        let (runtime_tx, _rx) = mpsc::unbounded_channel();
        let mut pending_exit = false;

        handle_action_with_env(
            &mut session,
            TuiAction::SubmitPrompt,
            &runtime_tx,
            &mut pending_exit,
            &env,
        );

        assert_eq!(session.app().input().text(), "after logout");
        assert!(session.app().transcript().entries().iter().any(|entry| {
            matches!(
                entry,
                crate::transcript::TranscriptEntry::Error { message }
                    if message.contains("OpenAI authentication is required before sending a prompt")
            )
        }));
    }

    #[test]
    fn tree_selector_key_input_updates_tree_query_not_prompt_input() {
        let fixture = CoreFixture::new();
        let mut session = fixture.make_session();
        let (runtime_tx, _rx) = mpsc::unbounded_channel();
        let mut pending_exit = false;
        let keymap = Keymap::default();
        session.app_mut().open_tree_selector(
            SessionTreeMode::Switch,
            [crate::tree_view::TreeSelectorRow::new(
                "entry-1",
                "alpha branch",
                "message  2026-05-12T00:00:00.000Z",
                0,
                true,
            )],
        );

        let should_exit = handle_key(
            &mut session,
            &keymap,
            KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE),
            &runtime_tx,
            &mut pending_exit,
        );

        assert!(!should_exit);
        assert_eq!(session.app().input().text(), "");
        assert_eq!(
            session
                .app()
                .tree_selector_overlay()
                .expect("tree selector should stay open")
                .state()
                .query(),
            "a"
        );
    }

    struct CoreFixture {
        temp: TempDir,
    }

    impl CoreFixture {
        fn new() -> Self {
            let temp = tempfile::tempdir().expect("create temp dir");
            fs::create_dir(temp.path().join("agent")).expect("create agent dir");
            fs::create_dir(temp.path().join("project")).expect("create project dir");
            Self { temp }
        }

        fn config(&self) -> CoreConfig {
            CoreConfig::load(CoreConfigOptions {
                cwd: Some(self.temp.path().join("project")),
                session_dir: None,
                path_env: PathEnv::from_map([
                    ("HOME", self.temp.path().to_string_lossy()),
                    (
                        "PI_CODING_AGENT_DIR",
                        self.temp.path().join("agent").to_string_lossy(),
                    ),
                ]),
            })
            .expect("load config")
        }

        fn make_session(&self) -> TuiSession {
            TuiSession::start(
                TuiCoreOptions {
                    config: self.config(),
                    prompt_options: PromptRunOptions {
                        provider: None,
                        mock: Some(CoreMockArg::OpenAiText),
                        model: None,
                        session_selection: SessionSelection::New,
                        no_context_files: true,
                        no_tools: true,
                        no_builtin_tools: false,
                        tool_allowlist: None,
                        system_prompt: None,
                        append_system_prompt: Vec::new(),
                        thinking_level: ThinkingLevel::Medium,
                    },
                },
                &BTreeMap::<String, String>::new(),
            )
            .expect("session should start")
        }

        fn make_live_session(&self, env: &BTreeMap<String, String>) -> TuiSession {
            TuiSession::start(
                TuiCoreOptions {
                    config: self.config(),
                    prompt_options: PromptRunOptions {
                        provider: Some(CoreProviderArg::OpenAi),
                        mock: None,
                        model: Some("gpt-5".to_owned()),
                        session_selection: SessionSelection::New,
                        no_context_files: true,
                        no_tools: true,
                        no_builtin_tools: false,
                        tool_allowlist: None,
                        system_prompt: None,
                        append_system_prompt: Vec::new(),
                        thinking_level: ThinkingLevel::Medium,
                    },
                },
                env,
            )
            .expect("live session should start")
        }

        fn auth_path(&self) -> PathBuf {
            self.config().paths.auth_path().to_owned()
        }

        fn settings_path(&self) -> PathBuf {
            self.config().paths.settings_path().to_owned()
        }

        fn write_openai_auth_file(&self, key: &str, base_url: &str) {
            fs::write(
                self.auth_path(),
                serde_json::json!({
                    "openai": {
                        "type": "api_key",
                        "key": key,
                        "baseUrl": base_url,
                    }
                })
                .to_string(),
            )
            .expect("write auth file");
        }
    }

    fn read_json(path: PathBuf) -> serde_json::Value {
        serde_json::from_str(&fs::read_to_string(path).expect("read JSON")).expect("parse JSON")
    }
}
