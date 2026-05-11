#![forbid(unsafe_code)]

use std::path::Path;

use crate::context::ContextFile;

#[derive(Debug, Clone, Copy)]
pub struct SystemPromptOptions<'a> {
    pub cwd: &'a Path,
    pub selected_tools: &'a [&'a str],
    pub custom_prompt: Option<&'a str>,
    pub append: &'a [String],
    pub context_files: &'a [ContextFile],
}

#[must_use]
pub fn build_system_prompt(options: SystemPromptOptions<'_>) -> String {
    let mut sections = Vec::new();

    sections.push(match options.custom_prompt {
        Some(custom_prompt) => custom_prompt.to_owned(),
        None => default_prompt(options.cwd, options.selected_tools),
    });

    if !options.context_files.is_empty() {
        sections.push(project_context(options.context_files));
    }

    sections.extend(
        options
            .append
            .iter()
            .filter(|entry| !entry.is_empty())
            .cloned(),
    );

    sections.join("\n\n")
}

fn default_prompt(cwd: &Path, selected_tools: &[&str]) -> String {
    let mut prompt = format!(
        "You are pi, a Rust-native headless coding agent.\nCurrent working directory: {}",
        cwd.display()
    );

    prompt.push_str("\nSelected tools:");
    if selected_tools.is_empty() {
        prompt.push_str("\n- none");
    } else {
        for tool in selected_tools {
            prompt.push_str("\n- ");
            prompt.push_str(tool);
        }
    }

    prompt
}

fn project_context(context_files: &[ContextFile]) -> String {
    let mut section = String::from("## Project Context");

    for file in context_files {
        section.push_str("\n\n### ");
        section.push_str(&file.name);
        section.push_str("\nPath: ");
        section.push_str(&file.path.display().to_string());
        section.push_str("\n\n");
        section.push_str(&file.content);
    }

    section
}
