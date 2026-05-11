use std::path::PathBuf;

use pi_headless::{
    context::ContextFile,
    system_prompt::{SystemPromptOptions, build_system_prompt},
};

#[test]
fn default_prompt_contains_cwd() {
    let cwd = PathBuf::from("/tmp/project");

    let prompt = build_system_prompt(SystemPromptOptions {
        cwd: &cwd,
        selected_tools: &[],
        custom_prompt: None,
        append: &[],
        context_files: &[],
    });

    assert!(prompt.contains("/tmp/project"));
}

#[test]
fn default_prompt_lists_selected_tools() {
    let cwd = PathBuf::from("/tmp/project");

    let prompt = build_system_prompt(SystemPromptOptions {
        cwd: &cwd,
        selected_tools: &["read", "write"],
        custom_prompt: None,
        append: &[],
        context_files: &[],
    });

    assert!(prompt.contains("Selected tools"));
    assert!(prompt.contains("- read"));
    assert!(prompt.contains("- write"));
}

#[test]
fn custom_prompt_replaces_default_prompt_body() {
    let cwd = PathBuf::from("/tmp/project");

    let prompt = build_system_prompt(SystemPromptOptions {
        cwd: &cwd,
        selected_tools: &["read"],
        custom_prompt: Some("Custom system prompt."),
        append: &[],
        context_files: &[],
    });

    assert!(prompt.starts_with("Custom system prompt."));
    assert!(!prompt.contains("Selected tools"));
}

#[test]
fn append_prompt_is_appended() {
    let cwd = PathBuf::from("/tmp/project");
    let append = vec!["Extra instruction.".to_owned()];

    let prompt = build_system_prompt(SystemPromptOptions {
        cwd: &cwd,
        selected_tools: &[],
        custom_prompt: None,
        append: &append,
        context_files: &[],
    });

    assert!(prompt.ends_with("Extra instruction."));
}

#[test]
fn context_files_are_included_under_project_context_section() {
    let cwd = PathBuf::from("/tmp/project");
    let context_files = vec![ContextFile {
        name: "AGENTS.md".to_owned(),
        path: cwd.join("AGENTS.md"),
        content: "Project instructions.".to_owned(),
    }];

    let prompt = build_system_prompt(SystemPromptOptions {
        cwd: &cwd,
        selected_tools: &[],
        custom_prompt: None,
        append: &[],
        context_files: &context_files,
    });

    assert!(prompt.contains("## Project Context"));
    assert!(prompt.contains("### AGENTS.md"));
    assert!(prompt.contains("Project instructions."));
}

#[test]
fn prompt_sections_are_ordered_base_context_then_append() {
    let cwd = PathBuf::from("/tmp/project");
    let append = vec!["Extra instruction.".to_owned()];
    let context_files = vec![ContextFile {
        name: "AGENTS.md".to_owned(),
        path: cwd.join("AGENTS.md"),
        content: "Project instructions.".to_owned(),
    }];

    let prompt = build_system_prompt(SystemPromptOptions {
        cwd: &cwd,
        selected_tools: &["read"],
        custom_prompt: Some("Custom system prompt."),
        append: &append,
        context_files: &context_files,
    });

    assert!(
        prompt.find("Custom system prompt.").unwrap() < prompt.find("## Project Context").unwrap()
    );
    assert!(
        prompt.find("## Project Context").unwrap() < prompt.find("Extra instruction.").unwrap()
    );
}
