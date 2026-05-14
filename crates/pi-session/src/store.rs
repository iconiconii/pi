use std::{
    cmp::Reverse,
    fs::{self, File, OpenOptions},
    io::{BufRead, BufReader, Write},
    path::{Component, Path, PathBuf},
    time::SystemTime,
};

use pi_ai_types::message::AiMessage;

use crate::tree::SessionTree;
use crate::{
    error::SessionError,
    tree,
    types::{
        BranchSummaryEntry, CompactionEntry, LabelEntry, SessionEntry, SessionHeader,
        SessionInfoEntry,
    },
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
    active_leaf_id: Option<String>,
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
            active_leaf_id: None,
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
            active_leaf_id: None,
        })
    }

    /// Appends one newline-delimited JSON session entry.
    ///
    /// Appending any non-header entry advances the in-memory active cursor to the appended entry
    /// id so subsequent reads follow the branch that just received new writes.
    ///
    /// # Errors
    ///
    /// Returns [`SessionError`] if the file cannot be opened for append, the entry cannot be
    /// serialized, or the bytes cannot be written.
    pub fn append(&mut self, entry: SessionEntry) -> Result<(), SessionError> {
        let mut file = OpenOptions::new().append(true).open(&self.path)?;
        let appended_entry_id = tree::entry_id(&entry).map(str::to_owned);

        write_entry(&mut file, &entry)?;
        self.entries.push(entry);
        self.active_leaf_id = appended_entry_id;

        Ok(())
    }

    /// Appends a compaction summary entry.
    ///
    /// # Errors
    ///
    /// Returns [`SessionError`] if the entry cannot be appended to the JSONL session file.
    pub fn append_compaction(&mut self, entry: CompactionEntry) -> Result<(), SessionError> {
        self.append(SessionEntry::Compaction(entry))
    }

    /// Appends a branch summary entry.
    ///
    /// # Errors
    ///
    /// Returns [`SessionError`] if the entry cannot be appended to the JSONL session file.
    pub fn append_branch_summary(&mut self, entry: BranchSummaryEntry) -> Result<(), SessionError> {
        self.append(SessionEntry::BranchSummary(entry))
    }

    /// Appends a branch label entry.
    ///
    /// # Errors
    ///
    /// Returns [`SessionError`] if the entry cannot be appended to the JSONL session file.
    pub fn append_label(&mut self, entry: LabelEntry) -> Result<(), SessionError> {
        self.append(SessionEntry::Label(entry))
    }

    /// Appends session metadata.
    ///
    /// # Errors
    ///
    /// Returns [`SessionError`] if the entry cannot be appended to the JSONL session file.
    pub fn append_session_info_entry(
        &mut self,
        entry: SessionInfoEntry,
    ) -> Result<(), SessionError> {
        self.append(SessionEntry::SessionInfo(entry))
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

    #[must_use]
    /// Returns the current in-memory cursor if one has been selected or advanced by append;
    /// otherwise falls back to the latest entry id in the file.
    pub fn leaf_id(&self) -> Option<&str> {
        self.active_leaf_id
            .as_deref()
            .or_else(|| self.last_entry_id())
    }

    /// Switches the in-memory active cursor without mutating the JSONL file.
    ///
    /// The selected entry does not need to be terminal. Appending after switching advances the
    /// cursor to the newly appended entry id.
    ///
    /// # Errors
    ///
    /// Returns [`SessionError`] if the entry is missing.
    pub fn switch_leaf(&mut self, entry_id: &str) -> Result<(), SessionError> {
        if self.entry(entry_id).is_none() {
            return Err(SessionError::EntryNotFound {
                id: entry_id.to_owned(),
            });
        }

        self.active_leaf_id = Some(entry_id.to_owned());
        Ok(())
    }

    pub fn reset_leaf(&mut self) {
        self.active_leaf_id = None;
    }

    #[must_use]
    pub fn entry(&self, entry_id: &str) -> Option<&SessionEntry> {
        self.entries
            .iter()
            .find(|entry| tree::entry_id(entry) == Some(entry_id))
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
        let branch = self.branch_entries_from(None)?;
        let mut fork = Self::create_new(path, header)?;

        for entry in branch {
            fork.append(entry)?;
        }

        Ok(fork)
    }

    /// Creates a new JSONL session from the selected branch and matching labels.
    ///
    /// # Errors
    ///
    /// Returns [`SessionError`] if the branch is invalid or the target file cannot be written.
    pub fn clone_branch_to(
        &self,
        leaf_id: &str,
        path: impl AsRef<Path>,
        header: SessionHeader,
    ) -> Result<Self, SessionError> {
        let branch = tree::clone_branch_entries(&self.entries, leaf_id)?;
        let mut fork = Self::create_new(path, header)?;

        for entry in branch {
            fork.append(entry)?;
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
        tree::active_messages(&self.entries, self.leaf_id())
    }

    /// Returns cloned entries from the active leaf branch, excluding the session header.
    ///
    /// # Errors
    ///
    /// Returns [`SessionError`] if the active branch contains duplicate entry ids, references a
    /// missing parent, or contains a cycle.
    pub fn active_branch_entries(&self) -> Result<Vec<SessionEntry>, SessionError> {
        self.branch_entries_from(None)
    }

    /// Returns cloned entries from the selected branch, excluding the session header.
    ///
    /// # Errors
    ///
    /// Returns [`SessionError`] if the branch contains duplicate entry ids, references a missing
    /// parent, or contains a cycle.
    pub fn branch_entries_from(
        &self,
        leaf_id: Option<&str>,
    ) -> Result<Vec<SessionEntry>, SessionError> {
        tree::branch_entries(&self.entries, leaf_id.or(self.leaf_id()))
            .map(|entries| entries.into_iter().cloned().collect())
    }

    /// Builds a flat session tree for the current active leaf selection.
    ///
    /// # Errors
    ///
    /// Returns [`SessionError`] if the session graph contains duplicate ids or the active path is
    /// invalid.
    pub fn session_tree(&self) -> Result<SessionTree, SessionError> {
        tree::session_tree(&self.entries, self.leaf_id())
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
        | SessionEntry::Compaction(_)
        | SessionEntry::BranchSummary(_)
        | SessionEntry::Label(_)
        | SessionEntry::ModelChange(_)
        | SessionEntry::ThinkingLevelChange(_)
        | SessionEntry::Custom(_)
        | SessionEntry::CustomMessage(_) => None,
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
