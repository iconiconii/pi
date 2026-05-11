use std::{
    fs::{File, OpenOptions},
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
};

use pi_ai_types::message::AiMessage;

use crate::{
    error::SessionError,
    tree,
    types::{SessionEntry, SessionHeader},
};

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
}

fn write_entry(mut writer: impl Write, entry: &SessionEntry) -> Result<(), SessionError> {
    serde_json::to_writer(&mut writer, entry)
        .map_err(|source| SessionError::Serialize { source })?;
    writer.write_all(b"\n")?;
    writer.flush()?;

    Ok(())
}
