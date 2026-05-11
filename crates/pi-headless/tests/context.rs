use std::fs;

use pi_headless::context::load_context_files;

#[test]
fn discovers_agents_and_claude_files_from_cwd_upward() {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("AGENTS.md"), "root agents").unwrap();
    let project = root.path().join("project");
    fs::create_dir(&project).unwrap();
    fs::write(project.join("CLAUDE.md"), "project claude").unwrap();

    let files = load_context_files(&project, true).unwrap();

    assert_eq!(
        files
            .iter()
            .map(|file| file.name.as_str())
            .collect::<Vec<_>>(),
        vec!["AGENTS.md", "CLAUDE.md"]
    );
    assert_eq!(files[0].content, "root agents");
    assert_eq!(files[1].content, "project claude");
}

#[test]
fn include_false_returns_empty() {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("AGENTS.md"), "root agents").unwrap();

    let files = load_context_files(root.path(), false).unwrap();

    assert!(files.is_empty());
}

#[test]
fn normalizes_cwd_before_discovering_ancestors() {
    let root = tempfile::tempdir().unwrap();
    let project = root.path().join("project");
    let other = root.path().join("other");
    fs::create_dir(&project).unwrap();
    fs::create_dir(&other).unwrap();
    fs::write(project.join("AGENTS.md"), "project agents").unwrap();
    fs::write(other.join("CLAUDE.md"), "other claude").unwrap();

    let lexical_cwd = project.join("..").join("other");
    let files = load_context_files(&lexical_cwd, true).unwrap();

    assert_eq!(
        files
            .iter()
            .map(|file| (file.name.as_str(), file.content.as_str()))
            .collect::<Vec<_>>(),
        vec![("CLAUDE.md", "other claude")]
    );
}

#[test]
fn keeps_same_name_context_files_from_multiple_levels_in_order() {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("AGENTS.md"), "root agents").unwrap();
    let project = root.path().join("project");
    fs::create_dir(&project).unwrap();
    fs::write(project.join("AGENTS.md"), "project agents").unwrap();

    let files = load_context_files(&project, true).unwrap();

    assert_eq!(
        files
            .iter()
            .map(|file| (file.name.as_str(), file.content.as_str()))
            .collect::<Vec<_>>(),
        vec![
            ("AGENTS.md", "root agents"),
            ("AGENTS.md", "project agents")
        ]
    );
}
