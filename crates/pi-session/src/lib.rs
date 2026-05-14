#![forbid(unsafe_code)]

pub mod error;
mod store;
mod tree;
mod types;

pub use error::SessionError;
pub use store::{SessionStore, SessionSummary, list_sessions, resolve_session};
pub use tree::{SessionTree, SessionTreeEntryType, SessionTreeNode};
pub use types::{
    BranchSummaryEntry, CompactionEntry, CustomEntry, CustomMessageEntry, LabelEntry, MessageEntry,
    ModelChangeEntry, SessionEntry, SessionHeader, SessionInfoEntry, ThinkingLevelChangeEntry,
};
