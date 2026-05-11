use std::fmt::Write as _;

use pi_model_resolver::resolver::ModelCatalogEntry;
use serde_json::json;

use crate::{HeadlessError, HeadlessWriter};

#[must_use]
pub fn filter_models<'a>(
    models: &'a [ModelCatalogEntry],
    search: Option<&str>,
) -> Vec<&'a ModelCatalogEntry> {
    let Some(search) = search.map(str::trim).filter(|search| !search.is_empty()) else {
        return models.iter().collect();
    };
    let search = search.to_lowercase();

    models
        .iter()
        .filter(|entry| {
            entry.model.provider.0.to_lowercase().contains(&search)
                || entry.model.id.to_lowercase().contains(&search)
                || entry.display_name.to_lowercase().contains(&search)
        })
        .collect()
}

/// Writes a human-readable model catalog.
///
/// # Errors
///
/// Returns an error when stdout cannot be written.
pub fn write_model_list_text(
    writer: &mut impl HeadlessWriter,
    models: &[ModelCatalogEntry],
    search: Option<&str>,
) -> Result<(), HeadlessError> {
    let models = filter_models(models, search);
    let mut output = String::new();

    if models.is_empty() {
        output.push_str("No models found\n");
    } else {
        output.push_str("provider model thinking tools vision json source\n");
        for entry in models {
            let thinking = entry
                .capabilities
                .thinking
                .map_or("off", pi_ai_types::model::ThinkingLevel::as_str);
            let tools = bool_label(entry.capabilities.tools);
            let vision = bool_label(entry.capabilities.vision);
            let json_output = bool_label(entry.capabilities.json_output);
            let _ = writeln!(
                output,
                "{} {} {} {} {} {} {}",
                entry.model.provider.0,
                entry.model.id,
                thinking,
                tools,
                vision,
                json_output,
                entry.source.as_str(),
            );
        }
    }

    writer.stdout(output.as_bytes())?;
    Ok(())
}

/// Writes a machine-readable model catalog.
///
/// # Errors
///
/// Returns an error when JSON serialization fails or stdout cannot be written.
pub fn write_model_list_json(
    writer: &mut impl HeadlessWriter,
    models: &[ModelCatalogEntry],
    search: Option<&str>,
) -> Result<(), HeadlessError> {
    let models = filter_models(models, search)
        .into_iter()
        .map(|entry| {
            json!({
                "providerId": entry.model.provider.0,
                "providerDisplayName": provider_display_name(&entry.model.provider.0),
                "modelId": entry.model.id,
                "displayName": entry.display_name,
                "capabilities": {
                    "tools": entry.capabilities.tools,
                    "vision": entry.capabilities.vision,
                    "thinking": entry.capabilities.thinking.map(pi_ai_types::model::ThinkingLevel::as_str),
                    "jsonOutput": entry.capabilities.json_output,
                },
                "source": entry.source.as_str(),
            })
        })
        .collect::<Vec<_>>();
    let mut line = serde_json::to_vec(&json!({
        "type": "model_list",
        "models": models,
    }))?;
    line.push(b'\n');
    writer.stdout(&line)?;
    Ok(())
}

fn bool_label(value: bool) -> &'static str {
    if value { "yes" } else { "no" }
}

fn provider_display_name(provider_id: &str) -> &str {
    match provider_id {
        "openai" => "OpenAI",
        value => value,
    }
}
