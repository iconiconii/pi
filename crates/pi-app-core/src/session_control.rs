#![forbid(unsafe_code)]

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use futures::StreamExt;
use pi_ai_provider::{ProviderClient, ProviderRequest};
use pi_ai_test_support::EchoProvider;
use pi_ai_types::{
    message::{AiMessage, UserMessage},
    model::{ModelId, ProviderId, ThinkingLevel},
    stream::AiStreamEvent,
};
use pi_auth_config::EnvProvider;
use pi_model_resolver::ModelResolver;
use pi_provider_registry::ProviderRegistry;
use pi_session::{CompactionEntry, SessionInfoEntry, SessionStore, SessionTreeEntryType};
use serde_json::json;
use uuid::Uuid;

use crate::PreparedPromptRun;
use crate::prompt_run::prepare_prompt_run_from_state;
use crate::{
    AppCoreError, CompactionFileOps, CompactionSettings, CoreConfig, PromptRunOptions,
    ProviderSelection, is_openai_prompt_capable_model, prepare_compaction,
    select_provider_from_env, serialize_conversation,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionTreeMode {
    Switch,
    Fork,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoreSessionTreeRow {
    pub entry_id: String,
    pub parent_id: Option<String>,
    pub depth: usize,
    pub kind: SessionTreeEntryType,
    pub label: Option<String>,
    pub timestamp: String,
    pub on_active_path: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoreCompactionResult {
    pub entry_id: String,
    pub summary: String,
    pub first_kept_entry_id: String,
    pub tokens_before: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompactionSummaryRequest {
    pub manual_instructions: Option<String>,
    pub previous_summary: Option<String>,
    pub conversation: String,
    pub turn_prefix_conversation: String,
    pub first_kept_entry_id: String,
    pub tokens_before: u64,
    pub is_split_turn: bool,
    pub file_ops: CompactionFileOps,
}

#[async_trait::async_trait]
pub trait CompactionSummarizer: Send {
    async fn summarize(
        &mut self,
        request: CompactionSummaryRequest,
    ) -> Result<String, AppCoreError>;
}

pub struct ProviderCompactionSummarizer {
    provider: Box<dyn ProviderClient>,
    model: ModelId,
}

impl ProviderCompactionSummarizer {
    #[must_use]
    pub fn new(provider: Box<dyn ProviderClient>, model: ModelId) -> Self {
        Self { provider, model }
    }
}

#[async_trait::async_trait]
impl CompactionSummarizer for ProviderCompactionSummarizer {
    async fn summarize(
        &mut self,
        request: CompactionSummaryRequest,
    ) -> Result<String, AppCoreError> {
        let prompt = compaction_summary_prompt(&request);
        let mut stream = self
            .provider
            .stream(ProviderRequest {
                model: self.model.clone(),
                system_prompt: Some(
                    "Summarize the prior coding-agent conversation so a future turn can continue safely."
                        .to_owned(),
                ),
                messages: vec![AiMessage::User(UserMessage {
                    content: pi_ai_types::content::UserContent::Text(prompt),
                    timestamp: timestamp_millis(),
                })],
                tools: Vec::new(),
                thinking_level: Some(ThinkingLevel::Off),
            })
            .await?;

        let mut summary = String::new();
        while let Some(event) = stream.next().await {
            match event? {
                AiStreamEvent::TextDelta { text } => summary.push_str(&text),
                AiStreamEvent::Content { content } => {
                    for part in content {
                        if let pi_ai_types::content::AssistantContentPart::Text { text, .. } = part
                        {
                            summary.push_str(&text);
                        }
                    }
                }
                AiStreamEvent::ThinkingDelta { .. }
                | AiStreamEvent::ToolCall(_)
                | AiStreamEvent::Usage { .. }
                | AiStreamEvent::Stop { .. } => {}
            }
        }

        Ok(summary.trim().to_owned())
    }
}

/// Builds a provider-backed compaction summarizer from the current run selection.
///
/// # Errors
///
/// Returns provider/model/auth errors when the selected model cannot summarize.
pub fn create_compaction_summarizer(
    config: &CoreConfig,
    prompt_options: &PromptRunOptions,
    env: &impl EnvProvider,
) -> Result<ProviderCompactionSummarizer, AppCoreError> {
    match select_provider_from_env(
        prompt_options.provider,
        prompt_options.mock,
        prompt_options.model.as_deref(),
        &config.settings,
        env,
    )? {
        ProviderSelection::MockOpenAiText => Ok(ProviderCompactionSummarizer::new(
            Box::<EchoProvider>::default(),
            model_id("openai-text", "openai-text"),
        )),
        ProviderSelection::LiveOpenAi { model } => {
            if !is_openai_prompt_capable_model(&model) {
                return Err(AppCoreError::ModelNotPromptCapable {
                    provider: "openai".to_owned(),
                    model,
                });
            }
            let registry = ProviderRegistry::builtin();
            let resolver = ModelResolver::new(registry.clone());
            let model_resolution = resolver.resolve_model(model_id("openai", model))?;
            let provider =
                registry.openai_client_from_sources(env, config.openai_auth_file.clone())?;
            Ok(ProviderCompactionSummarizer::new(
                provider,
                model_resolution.model,
            ))
        }
    }
}

/// Loads a flattened session tree for the current prepared run.
///
/// # Errors
///
/// Returns an error when its tree cannot be built.
pub fn load_session_tree(
    prepared: &PreparedPromptRun,
) -> Result<Vec<CoreSessionTreeRow>, AppCoreError> {
    load_store_session_tree(prepared.runtime.session())
}

/// Loads a flattened session tree from a session store.
///
/// # Errors
///
/// Returns an error when its tree cannot be built.
pub fn load_store_session_tree(
    store: &SessionStore,
) -> Result<Vec<CoreSessionTreeRow>, AppCoreError> {
    Ok(flatten_session_tree(store.session_tree()?))
}

/// Switches the active leaf for the current prepared run.
///
/// # Errors
///
/// Returns an error when the leaf id is unknown.
pub fn switch_session_leaf(
    _config: &CoreConfig,
    mut prepared: PreparedPromptRun,
    entry_id: &str,
) -> Result<PreparedPromptRun, AppCoreError> {
    switch_store_leaf(prepared.runtime.session_mut(), entry_id)?;
    Ok(prepared)
}

/// Switches the active leaf on a session store.
///
/// # Errors
///
/// Returns an error when the leaf id is unknown.
pub fn switch_store_leaf(store: &mut SessionStore, entry_id: &str) -> Result<(), AppCoreError> {
    store.switch_leaf(entry_id)?;
    Ok(())
}

/// Forks the current prepared run from a selected entry into a new session file and rebuilds it.
///
/// # Errors
///
/// Returns an error when the source session is ephemeral, the selected entry is invalid, the new
/// session file cannot be created, or runtime construction fails.
pub fn fork_session_from_entry(
    config: &CoreConfig,
    prepared: PreparedPromptRun,
    entry_id: &str,
) -> Result<PreparedPromptRun, AppCoreError> {
    let (runtime, session_path, _, session_guard, rebuild_state) = prepared.into_parts();
    let source_path = source_session_path(session_path.as_ref())?;
    let store = runtime.into_session();
    let fork_path = fork_store_branch_to_new_session(config, &store, &source_path, entry_id)?;
    let store = SessionStore::open(&fork_path)?;

    prepare_prompt_run_from_state(
        config,
        rebuild_state,
        store,
        Some(fork_path),
        false,
        session_guard,
    )
}

/// Clones a selected branch into a new saved session and returns the new session path.
///
/// # Errors
///
/// Returns an error when the source path is invalid, the selected branch is invalid,
/// or the new session file cannot be created.
pub fn fork_store_branch_to_new_session(
    config: &CoreConfig,
    source: &SessionStore,
    source_path: &Path,
    entry_id: &str,
) -> Result<PathBuf, AppCoreError> {
    fs::create_dir_all(&config.session_dir)?;
    let fork_id = Uuid::new_v4().to_string();
    let fork_path = config.session_dir.join(format!("{fork_id}.jsonl"));
    source.clone_branch_to(
        entry_id,
        &fork_path,
        session_header(
            fork_id,
            &config.cwd,
            Some(source_path.to_string_lossy().into_owned()),
        ),
    )?;

    Ok(fork_path)
}

/// Appends a session-info entry that updates the display name for the current prepared run.
///
/// # Errors
///
/// Returns an error when the name entry cannot be persisted.
pub fn append_session_name(
    prepared: &mut PreparedPromptRun,
    name: &str,
) -> Result<(), AppCoreError> {
    append_store_session_name(prepared.runtime.session_mut(), name)
}

/// Appends a session-info name entry to a session store.
///
/// # Errors
///
/// Returns an error when the name entry cannot be persisted.
pub fn append_store_session_name(store: &mut SessionStore, name: &str) -> Result<(), AppCoreError> {
    let parent_id = store.leaf_id().map(str::to_owned);

    store.append_session_info_entry(SessionInfoEntry {
        id: format!("entry-{}", Uuid::new_v4()),
        parent_id,
        timestamp: timestamp(),
        name: Some(name.to_owned()),
    })?;

    Ok(())
}

/// Prepares and appends a compaction entry only after a summarizer succeeds.
///
/// # Errors
///
/// Returns an error when compaction preparation fails, summary generation fails, or the
/// compaction entry cannot be persisted.
pub async fn compact_session_with_summarizer<S>(
    prepared: &mut PreparedPromptRun,
    settings: CompactionSettings,
    summarizer: &mut S,
) -> Result<Option<CoreCompactionResult>, AppCoreError>
where
    S: CompactionSummarizer,
{
    compact_store_with_summarizer(prepared.runtime.session_mut(), settings, summarizer).await
}

/// Prepares and appends a compaction entry to a session store only after a summarizer succeeds.
///
/// # Errors
///
/// Returns an error when compaction preparation fails, summary generation fails, or the
/// compaction entry cannot be persisted.
pub async fn compact_store_with_summarizer<S>(
    store: &mut SessionStore,
    settings: CompactionSettings,
    summarizer: &mut S,
) -> Result<Option<CoreCompactionResult>, AppCoreError>
where
    S: CompactionSummarizer,
{
    compact_store_with_summarizer_and_instructions(store, settings, None, summarizer).await
}

/// Prepares and appends a compaction entry with optional user instructions.
///
/// # Errors
///
/// Returns an error when compaction preparation fails, summary generation fails, or the
/// compaction entry cannot be persisted.
pub async fn compact_store_with_summarizer_and_instructions<S>(
    store: &mut SessionStore,
    settings: CompactionSettings,
    manual_instructions: Option<String>,
    summarizer: &mut S,
) -> Result<Option<CoreCompactionResult>, AppCoreError>
where
    S: CompactionSummarizer,
{
    let branch_entries = store.active_branch_entries()?;
    let Some(preparation) = prepare_compaction(&branch_entries, settings)? else {
        return Ok(None);
    };

    let summary = summarizer
        .summarize(CompactionSummaryRequest {
            manual_instructions,
            previous_summary: preparation.previous_summary.clone(),
            conversation: serialize_conversation(&preparation.messages_to_summarize),
            turn_prefix_conversation: serialize_conversation(&preparation.turn_prefix_messages),
            first_kept_entry_id: preparation.first_kept_entry_id.clone(),
            tokens_before: preparation.tokens_before,
            is_split_turn: preparation.is_split_turn,
            file_ops: preparation.file_ops.clone(),
        })
        .await?;

    let entry_id = format!("entry-{}", Uuid::new_v4());
    let parent_id = store.leaf_id().map(str::to_owned);
    store.append_compaction(CompactionEntry {
        id: entry_id.clone(),
        parent_id,
        timestamp: timestamp(),
        summary: summary.clone(),
        first_kept_entry_id: preparation.first_kept_entry_id.clone(),
        tokens_before: preparation.tokens_before,
        details: compaction_details(&preparation.file_ops),
        from_hook: None,
    })?;

    Ok(Some(CoreCompactionResult {
        entry_id,
        summary,
        first_kept_entry_id: preparation.first_kept_entry_id,
        tokens_before: preparation.tokens_before,
    }))
}

fn source_session_path(path: Option<&PathBuf>) -> Result<PathBuf, AppCoreError> {
    path.cloned()
        .ok_or_else(|| AppCoreError::InvalidSessionSelector {
            selector: "<ephemeral>".into(),
        })
}

fn flatten_session_tree(tree: pi_session::SessionTree) -> Vec<CoreSessionTreeRow> {
    let nodes = tree
        .nodes
        .into_iter()
        .map(|node| (node.entry_id.clone(), node))
        .collect::<HashMap<_, _>>();
    let mut rows = Vec::with_capacity(nodes.len());
    let mut stack = tree
        .roots
        .into_iter()
        .rev()
        .map(|entry_id| (entry_id, 0usize))
        .collect::<Vec<_>>();

    while let Some((entry_id, depth)) = stack.pop() {
        let Some(node) = nodes.get(&entry_id) else {
            continue;
        };

        rows.push(CoreSessionTreeRow {
            entry_id: node.entry_id.clone(),
            parent_id: node.parent_id.clone(),
            depth,
            kind: node.entry_type,
            label: node.label.clone(),
            timestamp: node.timestamp.clone(),
            on_active_path: node.on_active_path,
        });

        for child_id in node.children.iter().rev() {
            stack.push((child_id.clone(), depth + 1));
        }
    }

    rows
}

fn compaction_details(file_ops: &CompactionFileOps) -> Option<serde_json::Value> {
    if file_ops.read_files.is_empty() && file_ops.modified_files.is_empty() {
        return None;
    }

    Some(json!({
        "readFiles": file_ops.read_files,
        "modifiedFiles": file_ops.modified_files,
    }))
}

fn compaction_summary_prompt(request: &CompactionSummaryRequest) -> String {
    let mut sections = Vec::new();
    sections.push(
        "Create a concise but complete continuation summary for the conversation below.".to_owned(),
    );

    if let Some(previous_summary) = &request.previous_summary {
        sections.push(format!("Previous summary:\n{previous_summary}"));
    }

    if let Some(manual_instructions) = &request.manual_instructions {
        sections.push(format!(
            "User compaction instructions:\n{manual_instructions}"
        ));
    }

    sections.push(format!(
        "Conversation to summarize:\n{}",
        request.conversation
    ));

    if !request.turn_prefix_conversation.is_empty() {
        sections.push(format!(
            "Current turn prefix that must remain coherent:\n{}",
            request.turn_prefix_conversation
        ));
    }

    if !request.file_ops.read_files.is_empty() || !request.file_ops.modified_files.is_empty() {
        sections.push(format!(
            "Files read: {}\nFiles modified: {}",
            request.file_ops.read_files.join(", "),
            request.file_ops.modified_files.join(", ")
        ));
    }

    sections.push(format!(
        "First kept entry id: {}\nTokens before compaction: {}\nSplit turn: {}",
        request.first_kept_entry_id, request.tokens_before, request.is_split_turn
    ));
    sections.join("\n\n")
}

fn model_id(provider: impl Into<String>, id: impl Into<String>) -> ModelId {
    ModelId {
        provider: ProviderId(provider.into()),
        id: id.into(),
    }
}

fn session_header(
    id: String,
    cwd: &Path,
    parent_session: Option<String>,
) -> pi_session::SessionHeader {
    pi_session::SessionHeader {
        version: Some(2),
        id,
        timestamp: timestamp(),
        cwd: cwd.to_string_lossy().into_owned(),
        parent_session,
    }
}

fn timestamp() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs());
    let days = seconds / 86_400;
    let seconds_of_day = seconds % 86_400;
    let (year, month, day) = civil_from_days(i64::try_from(days).unwrap_or(i64::MAX));
    let hour = seconds_of_day / 3_600;
    let minute = (seconds_of_day % 3_600) / 60;
    let second = seconds_of_day % 60;

    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.000Z")
}

fn timestamp_millis() -> u64 {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    u64::try_from(millis).unwrap_or(u64::MAX)
}

fn civil_from_days(days_since_epoch: i64) -> (i64, u32, u32) {
    let days = days_since_epoch + 719_468;
    let era = if days >= 0 { days } else { days - 146_096 } / 146_097;
    let day_of_era = days - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = month_prime + if month_prime < 10 { 3 } else { -9 };
    let year = year + i64::from(month <= 2);

    (
        year,
        u32::try_from(month).unwrap_or(1),
        u32::try_from(day).unwrap_or(1),
    )
}
