use std::collections::{HashMap, HashSet};

use pi_ai_types::{
    content::UserContent,
    message::{AiMessage, UserMessage},
};
use serde_json::Value;

use crate::{
    error::SessionError,
    types::{
        BranchSummaryEntry, CompactionEntry, CustomEntry, CustomMessageEntry, LabelEntry,
        MessageEntry, ModelChangeEntry, SessionEntry, SessionInfoEntry, ThinkingLevelChangeEntry,
    },
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionTreeEntryType {
    Message,
    Compaction,
    BranchSummary,
    Label,
    ModelChange,
    ThinkingLevelChange,
    SessionInfo,
    Custom,
    CustomMessage,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionTree {
    pub nodes: Vec<SessionTreeNode>,
    pub roots: Vec<String>,
    pub active_leaf_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionTreeNode {
    pub entry_id: String,
    pub parent_id: Option<String>,
    pub children: Vec<String>,
    pub entry_type: SessionTreeEntryType,
    pub label: Option<String>,
    pub label_timestamp: Option<String>,
    pub on_active_path: bool,
    pub timestamp: String,
}

pub(crate) fn active_messages(
    entries: &[SessionEntry],
    leaf_id: Option<&str>,
) -> Result<Vec<AiMessage>, SessionError> {
    let branch = branch_entries(entries, leaf_id)?;
    let Some((compaction_index, compaction)) = latest_compaction(branch.as_slice()) else {
        return Ok(branch.into_iter().filter_map(context_message).collect());
    };

    let Some(first_kept_index) = branch
        .iter()
        .position(|entry| entry_id(entry) == Some(compaction.first_kept_entry_id.as_str()))
    else {
        return Err(SessionError::CompactionBoundaryMissing {
            compaction_id: compaction.id.clone(),
            first_kept_entry_id: compaction.first_kept_entry_id.clone(),
        });
    };

    let mut messages = vec![compaction_context_message(compaction)];

    messages.extend(
        branch[first_kept_index..compaction_index]
            .iter()
            .filter_map(|entry| context_message(entry)),
    );
    messages.extend(
        branch[(compaction_index + 1)..]
            .iter()
            .filter_map(|entry| context_message(entry)),
    );

    Ok(messages)
}

pub(crate) fn branch_entries<'a>(
    entries: &'a [SessionEntry],
    leaf_id: Option<&str>,
) -> Result<Vec<&'a SessionEntry>, SessionError> {
    let index = EntryIndex::build(entries)?;
    let active_leaf_id = resolved_leaf_id(entries, leaf_id);
    let active_path_ids = index.active_path_ids(active_leaf_id)?;

    Ok(active_path_ids
        .into_iter()
        .filter_map(|entry_id| index.entry_by_id.get(entry_id).copied())
        .collect())
}

pub(crate) fn session_tree(
    entries: &[SessionEntry],
    leaf_id: Option<&str>,
) -> Result<SessionTree, SessionError> {
    let index = EntryIndex::build(entries)?;
    let active_leaf_id = resolved_leaf_id(entries, leaf_id).map(str::to_owned);
    let active_path = index.active_path_set(active_leaf_id.as_deref())?;
    let labels = latest_labels(entries);

    let nodes = index
        .ordered_ids
        .iter()
        .filter_map(|entry_id| index.entry_by_id.get(entry_id).copied())
        .map(|entry| {
            let entry_id = entry_id(entry).expect("non-header entries are indexed");
            let (label, label_timestamp) = labels
                .get(entry_id)
                .cloned()
                .map_or((None, None), |(label, timestamp)| (label, Some(timestamp)));

            SessionTreeNode {
                entry_id: entry_id.to_owned(),
                parent_id: entry_parent_id(entry).map(str::to_owned),
                children: index
                    .children_by_parent
                    .get(entry_id)
                    .cloned()
                    .unwrap_or_default(),
                entry_type: entry_type(entry),
                label,
                label_timestamp,
                on_active_path: active_path.contains(entry_id),
                timestamp: entry_timestamp(entry).to_owned(),
            }
        })
        .collect();

    Ok(SessionTree {
        nodes,
        roots: index.roots.clone(),
        active_leaf_id,
    })
}

pub(crate) fn clone_branch_entries(
    entries: &[SessionEntry],
    leaf_id: &str,
) -> Result<Vec<SessionEntry>, SessionError> {
    let index = EntryIndex::build(entries)?;
    let branch_ids = index.active_path_set(Some(leaf_id))?;
    let mut cloned = Vec::new();

    for entry in entries {
        let Some(entry_id) = entry_id(entry) else {
            continue;
        };

        let should_clone = branch_ids.contains(entry_id)
            || matches!(entry, SessionEntry::Label(label) if branch_ids.contains(label.target_id.as_str())
                && label
                    .parent_id
                    .as_deref()
                    .is_none_or(|parent_id| branch_ids.contains(parent_id)));

        if should_clone {
            cloned.push(entry.clone());
        }
    }

    Ok(cloned)
}

pub(crate) fn entry_id(entry: &SessionEntry) -> Option<&str> {
    match entry {
        SessionEntry::Session(_) => None,
        SessionEntry::Message(entry) => Some(entry.id.as_str()),
        SessionEntry::Compaction(entry) => Some(entry.id.as_str()),
        SessionEntry::BranchSummary(entry) => Some(entry.id.as_str()),
        SessionEntry::Label(entry) => Some(entry.id.as_str()),
        SessionEntry::ModelChange(entry) => Some(entry.id.as_str()),
        SessionEntry::ThinkingLevelChange(entry) => Some(entry.id.as_str()),
        SessionEntry::SessionInfo(entry) => Some(entry.id.as_str()),
        SessionEntry::Custom(entry) => Some(entry.id.as_str()),
        SessionEntry::CustomMessage(entry) => Some(entry.id.as_str()),
    }
}

fn resolved_leaf_id<'a>(entries: &'a [SessionEntry], leaf_id: Option<&'a str>) -> Option<&'a str> {
    leaf_id.or_else(|| entries.iter().rev().find_map(entry_id))
}

fn latest_labels(entries: &[SessionEntry]) -> HashMap<&str, (Option<String>, String)> {
    let mut labels = HashMap::new();

    for entry in entries {
        let SessionEntry::Label(label) = entry else {
            continue;
        };

        labels.insert(
            label.target_id.as_str(),
            (label.label.clone(), label.timestamp.clone()),
        );
    }

    labels
}

fn entry_type(entry: &SessionEntry) -> SessionTreeEntryType {
    match entry {
        SessionEntry::Session(_) => unreachable!("session headers are not tree nodes"),
        SessionEntry::Message(_) => SessionTreeEntryType::Message,
        SessionEntry::Compaction(_) => SessionTreeEntryType::Compaction,
        SessionEntry::BranchSummary(_) => SessionTreeEntryType::BranchSummary,
        SessionEntry::Label(_) => SessionTreeEntryType::Label,
        SessionEntry::ModelChange(_) => SessionTreeEntryType::ModelChange,
        SessionEntry::ThinkingLevelChange(_) => SessionTreeEntryType::ThinkingLevelChange,
        SessionEntry::SessionInfo(_) => SessionTreeEntryType::SessionInfo,
        SessionEntry::Custom(_) => SessionTreeEntryType::Custom,
        SessionEntry::CustomMessage(_) => SessionTreeEntryType::CustomMessage,
    }
}

fn entry_parent_id(entry: &SessionEntry) -> Option<&str> {
    match entry {
        SessionEntry::Session(_) => None,
        SessionEntry::Message(entry) => parent_id(entry),
        SessionEntry::Compaction(entry) => compaction_parent_id(entry),
        SessionEntry::BranchSummary(entry) => branch_summary_parent_id(entry),
        SessionEntry::Label(entry) => label_parent_id(entry),
        SessionEntry::ModelChange(entry) => model_change_parent_id(entry),
        SessionEntry::ThinkingLevelChange(entry) => thinking_level_change_parent_id(entry),
        SessionEntry::SessionInfo(entry) => session_info_parent_id(entry),
        SessionEntry::Custom(entry) => custom_parent_id(entry),
        SessionEntry::CustomMessage(entry) => custom_message_parent_id(entry),
    }
}

fn entry_timestamp(entry: &SessionEntry) -> &str {
    match entry {
        SessionEntry::Session(entry) => entry.timestamp.as_str(),
        SessionEntry::Message(entry) => entry.timestamp.as_str(),
        SessionEntry::Compaction(entry) => entry.timestamp.as_str(),
        SessionEntry::BranchSummary(entry) => entry.timestamp.as_str(),
        SessionEntry::Label(entry) => entry.timestamp.as_str(),
        SessionEntry::ModelChange(entry) => entry.timestamp.as_str(),
        SessionEntry::ThinkingLevelChange(entry) => entry.timestamp.as_str(),
        SessionEntry::SessionInfo(entry) => entry.timestamp.as_str(),
        SessionEntry::Custom(entry) => entry.timestamp.as_str(),
        SessionEntry::CustomMessage(entry) => entry.timestamp.as_str(),
    }
}

struct EntryIndex<'a> {
    entry_by_id: HashMap<&'a str, &'a SessionEntry>,
    ordered_ids: Vec<&'a str>,
    children_by_parent: HashMap<&'a str, Vec<String>>,
    roots: Vec<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum VisitState {
    Visiting,
    Visited,
}

impl<'a> EntryIndex<'a> {
    fn build(entries: &'a [SessionEntry]) -> Result<Self, SessionError> {
        let mut entry_by_id = HashMap::new();
        let mut ordered_ids = Vec::new();

        for entry in entries {
            let Some(entry_id) = entry_id(entry) else {
                continue;
            };

            if entry_by_id.insert(entry_id, entry).is_some() {
                return Err(SessionError::DuplicateEntryId {
                    id: entry_id.to_owned(),
                });
            }

            ordered_ids.push(entry_id);
        }

        let mut children_by_parent = HashMap::<&str, Vec<String>>::new();
        let mut roots = Vec::new();

        for entry_id in &ordered_ids {
            let entry = entry_by_id
                .get(entry_id)
                .copied()
                .expect("indexed entry ids should resolve");

            match entry_parent_id(entry) {
                Some(parent_id) if entry_by_id.contains_key(parent_id) => {
                    children_by_parent
                        .entry(parent_id)
                        .or_default()
                        .push((*entry_id).to_owned());
                }
                Some(_) | None => roots.push((*entry_id).to_owned()),
            }
        }

        let index = Self {
            entry_by_id,
            ordered_ids,
            children_by_parent,
            roots,
        };
        index.validate_acyclic()?;
        Ok(index)
    }

    fn validate_acyclic(&self) -> Result<(), SessionError> {
        let mut states = HashMap::<&'a str, VisitState>::with_capacity(self.entry_by_id.len());

        for entry_id in &self.ordered_ids {
            if states.get(entry_id) == Some(&VisitState::Visited) {
                continue;
            }
            self.validate_path_acyclic(entry_id, &mut states)?;
        }

        Ok(())
    }

    fn validate_path_acyclic(
        &self,
        start_entry_id: &'a str,
        states: &mut HashMap<&'a str, VisitState>,
    ) -> Result<(), SessionError> {
        let mut path = Vec::new();
        let mut current = Some(start_entry_id);

        while let Some(entry_id) = current {
            match states.get(entry_id) {
                Some(VisitState::Visited) => break,
                Some(VisitState::Visiting) => {
                    return Err(SessionError::BranchCycle {
                        id: entry_id.to_owned(),
                    });
                }
                None => {}
            }

            states.insert(entry_id, VisitState::Visiting);
            path.push(entry_id);
            let entry = self
                .entry_by_id
                .get(entry_id)
                .copied()
                .expect("indexed entry ids should resolve");
            current =
                entry_parent_id(entry).filter(|parent_id| self.entry_by_id.contains_key(parent_id));
        }

        for entry_id in path {
            states.insert(entry_id, VisitState::Visited);
        }

        Ok(())
    }

    fn active_path_ids(&self, leaf_id: Option<&'a str>) -> Result<Vec<&'a str>, SessionError> {
        let Some(leaf_id) = leaf_id else {
            return Ok(Vec::new());
        };

        let mut path = Vec::new();
        let mut seen = HashSet::new();
        let mut current = Some(leaf_id);

        while let Some(entry_id) = current {
            if !seen.insert(entry_id) {
                return Err(SessionError::BranchCycle {
                    id: entry_id.to_owned(),
                });
            }

            let Some(entry) = self.entry_by_id.get(entry_id).copied() else {
                return Err(SessionError::EntryNotFound {
                    id: entry_id.to_owned(),
                });
            };

            path.push(entry_id);
            current = match entry_parent_id(entry) {
                Some(parent_id) if !self.entry_by_id.contains_key(parent_id) => {
                    return Err(SessionError::MissingParent {
                        id: entry_id.to_owned(),
                        parent_id: parent_id.to_owned(),
                    });
                }
                parent_id => parent_id,
            };
        }

        path.reverse();
        Ok(path)
    }

    fn active_path_set(&self, leaf_id: Option<&'a str>) -> Result<HashSet<&'a str>, SessionError> {
        self.active_path_ids(leaf_id)
            .map(|path| path.into_iter().collect())
    }
}

fn parent_id(entry: &MessageEntry) -> Option<&str> {
    entry.parent_id.as_deref()
}

fn model_change_parent_id(entry: &ModelChangeEntry) -> Option<&str> {
    entry.parent_id.as_deref()
}

fn compaction_parent_id(entry: &CompactionEntry) -> Option<&str> {
    entry.parent_id.as_deref()
}

fn branch_summary_parent_id(entry: &BranchSummaryEntry) -> Option<&str> {
    entry.parent_id.as_deref()
}

fn label_parent_id(entry: &LabelEntry) -> Option<&str> {
    entry.parent_id.as_deref()
}

fn thinking_level_change_parent_id(entry: &ThinkingLevelChangeEntry) -> Option<&str> {
    entry.parent_id.as_deref()
}

fn session_info_parent_id(entry: &SessionInfoEntry) -> Option<&str> {
    entry.parent_id.as_deref()
}

fn custom_parent_id(entry: &CustomEntry) -> Option<&str> {
    entry.parent_id.as_deref()
}

fn custom_message_parent_id(entry: &CustomMessageEntry) -> Option<&str> {
    entry.parent_id.as_deref()
}

fn latest_compaction<'a>(entries: &'a [&'a SessionEntry]) -> Option<(usize, &'a CompactionEntry)> {
    entries
        .iter()
        .enumerate()
        .rev()
        .find_map(|(index, entry)| match entry {
            SessionEntry::Compaction(compaction) => Some((index, compaction)),
            SessionEntry::Session(_)
            | SessionEntry::Message(_)
            | SessionEntry::BranchSummary(_)
            | SessionEntry::Label(_)
            | SessionEntry::ModelChange(_)
            | SessionEntry::ThinkingLevelChange(_)
            | SessionEntry::SessionInfo(_)
            | SessionEntry::Custom(_)
            | SessionEntry::CustomMessage(_) => None,
        })
}

fn context_message(entry: &SessionEntry) -> Option<AiMessage> {
    match entry {
        SessionEntry::Message(message_entry) => Some(message_entry.message.clone()),
        SessionEntry::BranchSummary(entry) => Some(user_context_message(format!(
            "Branch summary: {}",
            entry.summary
        ))),
        SessionEntry::CustomMessage(entry) => {
            custom_message_context_text(&entry.content).map(user_context_message)
        }
        SessionEntry::Session(_)
        | SessionEntry::Compaction(_)
        | SessionEntry::Label(_)
        | SessionEntry::ModelChange(_)
        | SessionEntry::ThinkingLevelChange(_)
        | SessionEntry::SessionInfo(_)
        | SessionEntry::Custom(_) => None,
    }
}

fn compaction_context_message(entry: &CompactionEntry) -> AiMessage {
    user_context_message(format!(
        "Compaction summary (tokens before: {}): {}",
        entry.tokens_before, entry.summary
    ))
}

fn user_context_message(text: String) -> AiMessage {
    AiMessage::User(UserMessage {
        content: UserContent::Text(text),
        timestamp: 0,
    })
}

fn custom_message_context_text(content: &Value) -> Option<String> {
    match content {
        Value::String(text) => Some(text.clone()),
        Value::Array(parts) => {
            let mut text_parts = Vec::with_capacity(parts.len());

            for part in parts {
                let Value::Object(object) = part else {
                    return None;
                };

                let Some(Value::String(part_type)) = object.get("type") else {
                    return None;
                };
                if part_type != "text" {
                    return None;
                }

                let Some(Value::String(text)) = object.get("text") else {
                    return None;
                };

                text_parts.push(text.as_str());
            }

            Some(text_parts.join("\n"))
        }
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::Object(_) => None,
    }
}
