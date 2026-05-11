use std::{
    cmp::Reverse,
    fs::{self, File, OpenOptions},
    io::{BufRead, BufReader, Write},
    path::{Component, Path, PathBuf},
    time::SystemTime,
};

use pi_ai_types::message::AiMessage;

use crate::{
    error::SessionError,
    tree,
    types::{SessionEntry, SessionHeader, SessionInfoEntry},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionSummary {
    pub id: String,
    pub path: PathBuf,
    pub cwd: String,
    pub created_at: String,
    pub modified_at: SystemTime,
    pub message_count: usize,
    pub name: Option<String>,
}

#[derive(Debug)]
pub struct SessionStore {
    path: PathBuf,
    header: SessionHeader,
    entries: Vec<SessionEntry>,
}

impl SessionStore {
    /// Creates a JSONL session store and writes the session header as the first entry.
    ///
    /// # Errors
    ///
    /// Returns [`SessionError`] if the file cannot be created or the header cannot be serialized.
    pub fn create(path: impl AsRef<Path>, header: SessionHeader) -> Result<Self, SessionError> {
        Self::create_with_options(path, header, false)
    }

    fn create_new(path: impl AsRef<Path>, header: SessionHeader) -> Result<Self, SessionError> {
        Self::create_with_options(path, header, true)
    }

    fn create_with_options(
        path: impl AsRef<Path>,
        header: SessionHeader,
        create_new: bool,
    ) -> Result<Self, SessionError> {
        let path = path.as_ref().to_path_buf();
        let header_entry = SessionEntry::Session(header.clone());
        let mut file = if create_new {
            OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)?
        } else {
            File::create(&path)?
        };

        write_entry(&mut file, &header_entry)?;

        Ok(Self {
            path,
            header,
            entries: vec![header_entry],
        })
    }

    /// Opens an existing JSONL session store.
    ///
    /// # Errors
    ///
    /// Returns [`SessionError`] if the file cannot be read, a JSONL entry cannot be parsed, or
    /// the first entry is not a session header.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, SessionError> {
        let path = path.as_ref().to_path_buf();
        let file = File::open(&path)?;
        let reader = BufReader::new(file);
        let mut entries = Vec::new();

        for (index, line) in reader.lines().enumerate() {
            let line = line?;

            if line.trim().is_empty() {
                continue;
            }

            let entry = serde_json::from_str::<SessionEntry>(&line).map_err(|source| {
                SessionError::Json {
                    line: index + 1,
                    source,
                }
            })?;

            entries.push(entry);
        }

        let Some(SessionEntry::Session(header)) = entries.first() else {
            return if entries.is_empty() {
                Err(SessionError::MissingHeader)
            } else {
                Err(SessionError::InvalidFirstEntry)
            };
        };

        Ok(Self {
            path,
            header: header.clone(),
            entries,
        })
    }

    /// Appends one newline-delimited JSON session entry.
    ///
    /// # Errors
    ///
    /// Returns [`SessionError`] if the file cannot be opened for append, the entry cannot be
    /// serialized, or the bytes cannot be written.
    pub fn append(&mut self, entry: SessionEntry) -> Result<(), SessionError> {
        let mut file = OpenOptions::new().append(true).open(&self.path)?;

        write_entry(&mut file, &entry)?;
        self.entries.push(entry);

        Ok(())
    }

    #[must_use]
    pub fn entries(&self) -> &[SessionEntry] {
        &self.entries
    }

    #[must_use]
    pub fn header(&self) -> &SessionHeader {
        &self.header
    }

    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    #[must_use]
    pub fn last_entry_id(&self) -> Option<&str> {
        self.entries.iter().rev().find_map(tree::entry_id)
    }

    /// Creates a new JSONL session by copying only the active branch entries.
    ///
    /// # Errors
    ///
    /// Returns [`SessionError`] if the active branch is invalid or the fork file cannot be
    /// created or written.
    pub fn fork_to(
        &self,
        path: impl AsRef<Path>,
        header: SessionHeader,
    ) -> Result<Self, SessionError> {
        let branch = tree::active_branch(&self.entries)?;
        let mut fork = Self::create_new(path, header)?;

        for entry in branch {
            fork.append(entry.clone())?;
        }

        Ok(fork)
    }

    /// Returns messages from the active leaf branch.
    ///
    /// # Errors
    ///
    /// Returns [`SessionError`] if the active branch contains duplicate entry ids, references a
    /// missing parent, or contains a cycle.
    pub fn active_messages(&self) -> Result<Vec<AiMessage>, SessionError> {
        tree::active_messages(&self.entries)
    }

    /// Returns cloned entries from the active leaf branch, excluding the session header.
    ///
    /// # Errors
    ///
    /// Returns [`SessionError`] if the active branch contains duplicate entry ids, references a
    /// missing parent, or contains a cycle.
    pub fn active_branch_entries(&self) -> Result<Vec<SessionEntry>, SessionError> {
        tree::active_branch(&self.entries).map(|entries| entries.into_iter().cloned().collect())
    }
}

/// Lists valid JSONL sessions in a directory sorted by modification time descending.
///
/// # Errors
///
/// Returns an error when the session directory cannot be read.
pub fn list_sessions(session_dir: impl AsRef<Path>) -> Result<Vec<SessionSummary>, SessionError> {
    let session_dir = session_dir.as_ref();
    let mut sessions = Vec::new();

    for entry in fs::read_dir(session_dir)? {
        let entry = entry?;
        let path = entry.path();

        if !is_jsonl_path(&path) {
            continue;
        }

        let metadata = entry.metadata()?;
        let Ok(store) = SessionStore::open(&path) else {
            continue;
        };
        let Ok(active_messages) = store.active_messages() else {
            continue;
        };

        sessions.push(SessionSummary {
            id: store.header.id.clone(),
            path,
            cwd: store.header.cwd.clone(),
            created_at: store.header.timestamp.clone(),
            modified_at: metadata.modified()?,
            message_count: active_messages.len(),
            name: latest_session_name(&store.entries),
        });
    }

    sessions.sort_by_key(|session| (Reverse(session.modified_at), Reverse(session.path.clone())));
    Ok(sessions)
}

/// Resolves a session selector to a JSONL path.
///
/// # Errors
///
/// Returns an error when the selector is invalid, ambiguous, unmatched, or the
/// session directory cannot be read.
pub fn resolve_session(
    session_dir: impl AsRef<Path>,
    selector: &str,
) -> Result<PathBuf, SessionError> {
    let session_dir = session_dir.as_ref();
    let path = PathBuf::from(selector);

    if selector.trim().is_empty() {
        return Err(SessionError::InvalidSessionSelector {
            selector: selector.to_owned(),
        });
    }

    if path.is_absolute() {
        return Ok(path);
    }

    if has_directory_components(&path) {
        return Err(SessionError::InvalidSessionSelector {
            selector: selector.to_owned(),
        });
    }

    if is_jsonl_path(&path) {
        return Ok(session_dir.join(path));
    }

    if path.extension().is_some() {
        return Err(SessionError::InvalidSessionSelector {
            selector: selector.to_owned(),
        });
    }

    let matches = list_sessions(session_dir)?
        .into_iter()
        .filter(|session| session.id.starts_with(selector))
        .map(|session| session.path)
        .collect::<Vec<_>>();

    match matches.as_slice() {
        [path] => Ok(path.clone()),
        [] => Err(SessionError::SessionNotFound {
            selector: selector.to_owned(),
            session_dir: session_dir.to_path_buf(),
        }),
        _ => Err(SessionError::AmbiguousSessionSelector {
            selector: selector.to_owned(),
        }),
    }
}

fn write_entry(mut writer: impl Write, entry: &SessionEntry) -> Result<(), SessionError> {
    serde_json::to_writer(&mut writer, entry)
        .map_err(|source| SessionError::Serialize { source })?;
    writer.write_all(b"\n")?;
    writer.flush()?;

    Ok(())
}

fn latest_session_name(entries: &[SessionEntry]) -> Option<String> {
    entries.iter().rev().find_map(|entry| match entry {
        SessionEntry::SessionInfo(SessionInfoEntry { name, .. }) => name.clone(),
        SessionEntry::Session(_)
        | SessionEntry::Message(_)
        | SessionEntry::ModelChange(_)
        | SessionEntry::ThinkingLevelChange(_) => None,
    })
}

fn is_jsonl_path(path: &Path) -> bool {
    path.extension().and_then(|value| value.to_str()) == Some("jsonl")
}

fn has_directory_components(path: &Path) -> bool {
    path.components()
        .any(|component| !matches!(component, Component::Normal(_)))
        || path.components().count() != 1
}
