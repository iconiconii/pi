use std::collections::{HashMap, HashSet};

use pi_ai_types::message::AiMessage;

use crate::{
    error::SessionError,
    types::{
        MessageEntry, ModelChangeEntry, SessionEntry, SessionInfoEntry, ThinkingLevelChangeEntry,
    },
};

pub(crate) fn active_messages(entries: &[SessionEntry]) -> Result<Vec<AiMessage>, SessionError> {
    active_branch(entries).map(|branch| {
        branch
            .into_iter()
            .filter_map(|entry| match entry {
                SessionEntry::Message(message_entry) => Some(message_entry.message.clone()),
                SessionEntry::Session(_)
                | SessionEntry::ModelChange(_)
                | SessionEntry::ThinkingLevelChange(_)
                | SessionEntry::SessionInfo(_) => None,
            })
            .collect()
    })
}

pub(crate) fn active_branch(entries: &[SessionEntry]) -> Result<Vec<&SessionEntry>, SessionError> {
    let mut entry_by_id = HashMap::new();

    for entry in entries {
        let Some(id) = entry_id(entry) else {
            continue;
        };

        if entry_by_id.insert(id, entry).is_some() {
            return Err(SessionError::DuplicateEntryId { id: id.to_owned() });
        }
    }

    let mut branch = Vec::new();
    let mut seen = HashSet::new();
    let mut current = entries.iter().rev().find_map(entry_id);

    while let Some(id) = current {
        if !seen.insert(id) {
            return Err(SessionError::BranchCycle { id: id.to_owned() });
        }

        let Some(entry) = entry_by_id.get(id).copied() else {
            return Err(SessionError::MissingParent {
                id: id.to_owned(),
                parent_id: id.to_owned(),
            });
        };

        branch.push(entry);
        current = match entry_parent_id(entry) {
            Some(parent_id) if !entry_by_id.contains_key(parent_id) => {
                return Err(SessionError::MissingParent {
                    id: id.to_owned(),
                    parent_id: parent_id.to_owned(),
                });
            }
            parent_id => parent_id,
        };
    }

    branch.reverse();
    Ok(branch)
}

pub(crate) fn entry_id(entry: &SessionEntry) -> Option<&str> {
    match entry {
        SessionEntry::Session(_) => None,
        SessionEntry::Message(entry) => Some(entry.id.as_str()),
        SessionEntry::ModelChange(entry) => Some(entry.id.as_str()),
        SessionEntry::ThinkingLevelChange(entry) => Some(entry.id.as_str()),
        SessionEntry::SessionInfo(entry) => Some(entry.id.as_str()),
    }
}

fn entry_parent_id(entry: &SessionEntry) -> Option<&str> {
    match entry {
        SessionEntry::Session(_) => None,
        SessionEntry::Message(entry) => parent_id(entry),
        SessionEntry::ModelChange(entry) => model_change_parent_id(entry),
        SessionEntry::ThinkingLevelChange(entry) => thinking_level_change_parent_id(entry),
        SessionEntry::SessionInfo(entry) => session_info_parent_id(entry),
    }
}

fn parent_id(entry: &MessageEntry) -> Option<&str> {
    entry.parent_id.as_deref()
}

fn model_change_parent_id(entry: &ModelChangeEntry) -> Option<&str> {
    entry.parent_id.as_deref()
}

fn thinking_level_change_parent_id(entry: &ThinkingLevelChangeEntry) -> Option<&str> {
    entry.parent_id.as_deref()
}

fn session_info_parent_id(entry: &SessionInfoEntry) -> Option<&str> {
    entry.parent_id.as_deref()
}
