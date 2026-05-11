use std::{
    fs,
    path::{Path, PathBuf},
};

use crate::HeadlessError;

#[derive(Debug, Clone, Eq, PartialEq)]
pub struct PromptInput {
    pub text: String,
}

#[derive(Debug, Clone, Copy)]
pub struct PromptInputOptions<'a> {
    pub cwd: &'a Path,
    pub messages: &'a [String],
    pub stdin: Option<&'a str>,
}

impl PromptInput {
    /// Loads prompt text from positional messages, `@file` references, and stdin.
    ///
    /// # Errors
    ///
    /// Returns a typed headless error when an `@file` reference cannot be read,
    /// points to a directory, or contains invalid UTF-8.
    pub fn load(options: PromptInputOptions<'_>) -> Result<Self, HeadlessError> {
        let mut pieces =
            Vec::with_capacity(options.messages.len() + usize::from(options.stdin.is_some()));

        for message in options.messages {
            pieces.push(load_message(options.cwd, message)?);
        }

        if let Some(stdin) = options.stdin {
            pieces.push(stdin.to_owned());
        }

        Ok(Self {
            text: pieces.join("\n"),
        })
    }
}

fn load_message(cwd: &Path, message: &str) -> Result<String, HeadlessError> {
    let Some(reference) = message.strip_prefix('@') else {
        return Ok(message.to_owned());
    };

    if reference.is_empty() {
        return Ok(message.to_owned());
    }

    let reference = PathBuf::from(reference);
    if reference.is_absolute() {
        return Err(HeadlessError::PromptInputPathNotRelative { path: reference });
    }

    let path = cwd.join(reference);
    if path.is_dir() {
        return Err(HeadlessError::PromptInputPathIsDirectory { path });
    }

    let bytes = fs::read(&path).map_err(|source| HeadlessError::PromptInputFileRead {
        path: path.clone(),
        source,
    })?;

    std::str::from_utf8(&bytes)
        .map(str::to_owned)
        .map_err(|source| HeadlessError::PromptInputFileUtf8 { path, source })
}
