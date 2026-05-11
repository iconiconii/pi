#![forbid(unsafe_code)]

use std::{
    fs,
    path::{Path, PathBuf},
};

use crate::AppCoreError;

const CONTEXT_FILE_NAMES: &[&str] = &["AGENTS.md", "CLAUDE.md"];

#[derive(Debug, Clone, Eq, PartialEq)]
pub struct ContextFile {
    pub name: String,
    pub path: PathBuf,
    pub content: String,
}

/// Loads project context files discovered from `cwd` upward.
///
/// # Errors
///
/// Returns an error when a discovered context file cannot be read.
pub fn load_context_files(
    cwd: &Path,
    include_context_files: bool,
) -> Result<Vec<ContextFile>, AppCoreError> {
    if !include_context_files {
        return Ok(Vec::new());
    }

    let canonical_cwd =
        cwd.canonicalize()
            .map_err(|source| AppCoreError::ContextDirectoryRead {
                path: cwd.to_path_buf(),
                source,
            })?;
    let mut directories = canonical_cwd.ancestors().collect::<Vec<_>>();
    directories.reverse();

    let mut files = Vec::new();
    for directory in directories {
        for name in CONTEXT_FILE_NAMES {
            let path = directory.join(name);
            if !path.is_file() {
                continue;
            }

            let content =
                fs::read_to_string(&path).map_err(|source| AppCoreError::ContextFileRead {
                    path: path.clone(),
                    source,
                })?;
            files.push(ContextFile {
                name: (*name).to_owned(),
                path,
                content,
            });
        }
    }

    Ok(files)
}
