use pi_ai_types::model::{ModelCapabilities, ModelId, ProviderId, ThinkingLevel};
use pi_headless::{
    HeadlessWriter,
    model_output::{filter_models, write_model_list_json, write_model_list_text},
};
use pi_model_resolver::resolver::{ModelCatalogEntry, ModelCatalogSource};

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

#[test]
fn text_model_list_contains_provider_model_and_capabilities() {
    let models = fixture_models();
    let mut writer = VecHeadlessWriter::default();

    write_model_list_text(&mut writer, &models, None).expect("text output should be written");

    let stdout = String::from_utf8(writer.stdout).expect("stdout should be UTF-8");
    assert!(stdout.contains("openai"));
    assert!(stdout.contains("gpt-5"));
    assert!(stdout.contains("tools"));
    assert!(writer.stderr.is_empty());
}

#[test]
fn json_model_list_is_single_json_object() {
    let models = fixture_models();
    let mut writer = VecHeadlessWriter::default();

    write_model_list_json(&mut writer, &models, None).expect("JSON output should be written");

    let value: serde_json::Value =
        serde_json::from_slice(&writer.stdout).expect("stdout should contain one JSON value");
    assert_eq!(value["type"], "model_list");
    assert_eq!(value["models"][0]["providerId"], "openai");
    assert_eq!(value["models"][0]["modelId"], "gpt-5");
    assert_eq!(value["models"][0]["source"], "builtin");
    assert!(writer.stderr.is_empty());
}

#[test]
fn model_list_search_filters_by_provider_model_or_display_name() {
    let models = fixture_models();

    let filtered = filter_models(&models, Some("nano"));

    assert_eq!(filtered.len(), 1);
    assert_eq!(filtered[0].model.id, "gpt-5-nano");
}

fn fixture_models() -> Vec<ModelCatalogEntry> {
    vec![
        ModelCatalogEntry {
            model: ModelId {
                provider: ProviderId("openai".into()),
                id: "gpt-5".into(),
            },
            display_name: "GPT-5".into(),
            capabilities: ModelCapabilities {
                tools: true,
                vision: true,
                thinking: Some(ThinkingLevel::High),
                json_output: true,
            },
            source: ModelCatalogSource::Builtin,
        },
        ModelCatalogEntry {
            model: ModelId {
                provider: ProviderId("openai".into()),
                id: "gpt-5-nano".into(),
            },
            display_name: "GPT-5 Nano".into(),
            capabilities: ModelCapabilities {
                tools: true,
                vision: true,
                thinking: Some(ThinkingLevel::Low),
                json_output: true,
            },
            source: ModelCatalogSource::Builtin,
        },
    ]
}
