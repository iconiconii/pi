use std::io;
use std::path::PathBuf;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum SessionError {
    #[error("session IO error")]
    Io(#[from] io::Error),
    #[error("failed to parse session JSONL at line {line}")]
    Json {
        line: usize,
        #[source]
        source: serde_json::Error,
    },
    #[error("failed to serialize session JSONL entry")]
    Serialize {
        #[source]
        source: serde_json::Error,
    },
    #[error("session JSONL is missing a session header")]
    MissingHeader,
    #[error("session JSONL first entry must be a session header")]
    InvalidFirstEntry,
    #[error("session branch entry {id} references missing parent {parent_id}")]
    MissingParent { id: String, parent_id: String },
    #[error("session branch contains a cycle at entry {id}")]
    BranchCycle { id: String },
    #[error("session branch contains duplicate entry id {id}")]
    DuplicateEntryId { id: String },
    #[error("session entry {id} was not found")]
    EntryNotFound { id: String },
    #[error(
        "compaction entry {compaction_id} first kept entry {first_kept_entry_id} is not on the active branch"
    )]
    CompactionBoundaryMissing {
        compaction_id: String,
        first_kept_entry_id: String,
    },
    #[error("invalid session selector {selector}")]
    InvalidSessionSelector { selector: String },
    #[error("session selector {selector} did not match any session in {session_dir}")]
    SessionNotFound {
        selector: String,
        session_dir: PathBuf,
    },
    #[error("session selector {selector} matched multiple sessions")]
    AmbiguousSessionSelector { selector: String },
}
