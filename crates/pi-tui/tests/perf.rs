use std::{collections::BTreeMap, fs, time::Instant};

use pi_ai_types::{model::ThinkingLevel, runtime::RuntimeEvent, stream::StopReason};
use pi_app_config::PathEnv;
use pi_app_core::{CoreConfig, CoreConfigOptions, CoreMockArg, PromptRunOptions, SessionSelection};
use pi_tui::{
    app::TuiApp,
    runtime_task::{RuntimeController, RuntimeTaskMessage},
    view::render_app,
};
use ratatui::{Terminal, backend::TestBackend};

const RENDER_FRAMES: u32 = 1_000;
const RUNTIME_EVENT_COUNT: usize = 10_000;

#[test]
#[ignore = "performance smoke; run explicitly with --ignored --nocapture"]
fn render_1000_frames_under_budget() {
    let app = app_with_transcript();
    let backend = TestBackend::new(100, 30);
    let mut terminal = Terminal::new(backend).expect("terminal should construct");

    let started = Instant::now();
    for _ in 0..RENDER_FRAMES {
        terminal
            .draw(|frame| render_app(frame, &app))
            .expect("draw should succeed");
    }
    let elapsed = started.elapsed();
    let average_micros = elapsed.as_micros() / u128::from(RENDER_FRAMES);

    println!(
        "render frames={RENDER_FRAMES} elapsed_ms={} avg_us={average_micros}",
        elapsed.as_millis()
    );
    assert!(
        elapsed.as_millis() < 2_500,
        "rendering {RENDER_FRAMES} frames took {elapsed:?}"
    );
}

#[test]
#[ignore = "performance smoke; run explicitly with --ignored --nocapture"]
fn event_loop_handles_10000_runtime_events_under_budget() {
    let mut app = TuiApp::new("openai-text", "openai-text");
    app.begin_prompt("perf test".to_owned());

    let started = Instant::now();
    for i in 0..RUNTIME_EVENT_COUNT {
        app.apply_runtime_event(RuntimeEvent::AssistantText {
            text: format!("token {i}"),
        });
    }
    let elapsed = started.elapsed();
    let avg_us = elapsed.as_micros() / RUNTIME_EVENT_COUNT as u128;

    println!(
        "event_loop events={RUNTIME_EVENT_COUNT} elapsed_ms={} avg_us={avg_us}",
        elapsed.as_millis()
    );
    assert!(
        elapsed.as_millis() < 500,
        "applying {RUNTIME_EVENT_COUNT} events took {elapsed:?}"
    );
}

#[tokio::test]
#[ignore = "performance smoke; run explicitly with --ignored --nocapture"]
async fn mock_runtime_task_two_prompts_under_budget() {
    let fixture = CoreFixture::new();
    let env = BTreeMap::<String, String>::new();
    let prepared =
        pi_app_core::prepare_prompt_run(&fixture.config(), CoreFixture::prompt_options(), &env)
            .expect("prepare should succeed");
    let mut controller = RuntimeController::new(prepared.runtime);

    let started = Instant::now();

    for prompt in ["hello", "second"] {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<RuntimeTaskMessage>();
        controller
            .submit_prompt(prompt.to_owned(), tx)
            .expect("submit should succeed");

        loop {
            match rx.recv().await.expect("channel open") {
                RuntimeTaskMessage::Finished { runtime, result } => {
                    result.expect("prompt should succeed");
                    controller.finish(runtime);
                    break;
                }
                RuntimeTaskMessage::Event(_) | RuntimeTaskMessage::Crashed { .. } => {}
            }
        }
    }

    let elapsed = started.elapsed();
    println!(
        "mock_runtime_task prompts=2 elapsed_ms={}",
        elapsed.as_millis()
    );
    assert!(
        elapsed.as_millis() < 1_000,
        "two mock runtime task prompts took {elapsed:?}"
    );
}

#[tokio::test]
#[ignore = "performance smoke; run explicitly with --ignored --nocapture"]
async fn mock_runtime_two_prompts_under_budget() {
    let fixture = CoreFixture::new();
    let env = BTreeMap::<String, String>::new();
    let prepared =
        pi_app_core::prepare_prompt_run(&fixture.config(), CoreFixture::prompt_options(), &env)
            .expect("prepare should succeed");
    let mut controller = RuntimeController::new(prepared.runtime);

    let started = Instant::now();

    for prompt in ["hello", "second"] {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<RuntimeTaskMessage>();
        controller
            .submit_prompt(prompt.to_owned(), tx)
            .expect("submit should succeed");

        loop {
            match rx.recv().await.expect("channel open") {
                RuntimeTaskMessage::Finished { runtime, result } => {
                    result.expect("prompt should succeed");
                    controller.finish(runtime);
                    break;
                }
                RuntimeTaskMessage::Event(_) | RuntimeTaskMessage::Crashed { .. } => {}
            }
        }
    }

    let elapsed = started.elapsed();
    println!("mock_runtime prompts=2 elapsed_ms={}", elapsed.as_millis());
    assert!(
        elapsed.as_millis() < 1_000,
        "two mock prompts took {elapsed:?}"
    );
}

fn app_with_transcript() -> TuiApp {
    let mut app = TuiApp::new("openai-text", "openai-text");
    for index in 0..100 {
        app.begin_prompt(format!("prompt {index}"));
        app.apply_runtime_event(RuntimeEvent::AssistantText {
            text: format!("answer {index}"),
        });
        app.apply_runtime_event(RuntimeEvent::Stop {
            reason: StopReason::Stop,
        });
    }
    app
}

struct CoreFixture {
    temp: tempfile::TempDir,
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

    fn prompt_options() -> PromptRunOptions {
        PromptRunOptions {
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
        }
    }
}
