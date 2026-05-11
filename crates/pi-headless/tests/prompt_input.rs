use std::fs;

use pi_headless::{
    HeadlessError,
    prompt_input::{PromptInput, PromptInputOptions},
};

#[test]
fn joins_positional_messages_with_newlines() {
    let temp_dir = TempDir::create();

    let input = PromptInput::load(PromptInputOptions {
        cwd: temp_dir.path(),
        messages: &["hello".into(), "world".into()],
        stdin: None,
    })
    .unwrap();

    assert_eq!(input.text, "hello\nworld");
}

#[test]
fn loads_at_file_reference_as_utf8() {
    let temp_dir = TempDir::create();
    fs::write(temp_dir.path().join("note.txt"), "file text").unwrap();

    let input = PromptInput::load(PromptInputOptions {
        cwd: temp_dir.path(),
        messages: &["@note.txt".into()],
        stdin: None,
    })
    .unwrap();

    assert_eq!(input.text, "file text");
}

#[test]
fn combines_stdin_after_positional_text() {
    let temp_dir = TempDir::create();

    let input = PromptInput::load(PromptInputOptions {
        cwd: temp_dir.path(),
        messages: &["prefix".into()],
        stdin: Some("from stdin"),
    })
    .unwrap();

    assert_eq!(input.text, "prefix\nfrom stdin");
}

#[test]
fn treats_bare_at_as_literal_prompt_text() {
    let temp_dir = TempDir::create();

    let input = PromptInput::load(PromptInputOptions {
        cwd: temp_dir.path(),
        messages: &["@".into()],
        stdin: None,
    })
    .unwrap();

    assert_eq!(input.text, "@");
}

#[test]
fn missing_at_file_returns_typed_error() {
    let temp_dir = TempDir::create();

    let error = PromptInput::load(PromptInputOptions {
        cwd: temp_dir.path(),
        messages: &["@missing.txt".into()],
        stdin: None,
    })
    .unwrap_err();

    assert!(matches!(error, HeadlessError::PromptInputFileRead { .. }));
}

#[test]
fn directory_at_file_returns_typed_error() {
    let temp_dir = TempDir::create();
    fs::create_dir(temp_dir.path().join("notes")).unwrap();

    let error = PromptInput::load(PromptInputOptions {
        cwd: temp_dir.path(),
        messages: &["@notes".into()],
        stdin: None,
    })
    .unwrap_err();

    assert!(matches!(
        error,
        HeadlessError::PromptInputPathIsDirectory { .. }
    ));
}

#[test]
fn invalid_utf8_at_file_returns_typed_error_without_contents() {
    let temp_dir = TempDir::create();
    fs::write(temp_dir.path().join("secret.bin"), b"secret-\xff-token").unwrap();

    let error = PromptInput::load(PromptInputOptions {
        cwd: temp_dir.path(),
        messages: &["@secret.bin".into()],
        stdin: None,
    })
    .unwrap_err();

    assert!(matches!(error, HeadlessError::PromptInputFileUtf8 { .. }));
    assert!(!error.to_string().contains("secret-"));
    assert!(!format!("{error:?}").contains("secret-"));
}

#[test]
fn absolute_at_file_returns_typed_error_without_reading_outside_cwd() {
    let temp_dir = TempDir::create();
    let absolute = temp_dir.path().join("outside.txt");
    fs::write(&absolute, "outside").unwrap();
    let message = format!("@{}", absolute.display());

    let error = PromptInput::load(PromptInputOptions {
        cwd: temp_dir.path(),
        messages: &[message],
        stdin: None,
    })
    .unwrap_err();

    assert!(matches!(
        error,
        HeadlessError::PromptInputPathNotRelative { .. }
    ));
}

struct TempDir(tempfile::TempDir);

impl TempDir {
    fn create() -> Self {
        Self(tempfile::tempdir().unwrap())
    }

    fn path(&self) -> &std::path::Path {
        self.0.path()
    }
}
