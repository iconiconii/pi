use pi_agent_runtime::AgentRuntime;
use pi_agent_types::{
    model::{ModelId, ProviderId},
    provider::StopReason,
    session::SessionHeader,
};
use pi_provider_fake::{FakeProvider, FakeStep};
use pi_session::SessionStore;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let temp_dir = tempfile::tempdir()?;
    let session_path = temp_dir.path().join("print-like-session.jsonl");
    let session = SessionStore::create(
        &session_path,
        SessionHeader {
            version: Some(2),
            id: "example-print-like".into(),
            timestamp: "2026-05-10T00:00:00.000Z".into(),
            cwd: temp_dir.path().to_string_lossy().into_owned(),
            parent_session: None,
        },
    )?;
    let provider = FakeProvider::new(vec![
        FakeStep::Text("hello from fake provider".into()),
        FakeStep::Stop(StopReason::Stop),
    ]);
    let model = ModelId {
        provider: ProviderId("fake".into()),
        id: "fake-model".into(),
    };
    let mut runtime = AgentRuntime::new(provider, session, model, Vec::new());

    for event in runtime.prompt("say hello").await? {
        println!("{event:?}");
    }

    Ok(())
}
