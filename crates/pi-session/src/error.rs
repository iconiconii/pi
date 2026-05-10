use std::io;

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
}
