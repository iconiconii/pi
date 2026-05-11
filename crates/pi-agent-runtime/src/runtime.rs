use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

use futures::StreamExt;
use pi_ai_provider::{ProviderClient, ProviderEventStream, ProviderRequest};
use pi_ai_types::{
    content::{AssistantContentPart, ToolResultContentPart, UserContent},
    message::{AiMessage, AssistantMessage, ToolResultMessage, UserMessage},
    model::{ModelId, ThinkingLevel},
    stream::{AiStreamEvent, StopReason},
    tool::{ToolCall, ToolDefinition, ToolResult},
    usage::{Usage, UsageCost},
};
use pi_session::{MessageEntry, SessionEntry, SessionStore};
use pi_tools::Tool;
use uuid::Uuid;

use crate::{RuntimeAbortHandle, RuntimeError, events::RuntimeEvent, tool_loop};

const DEFAULT_MAX_TOOL_ITERATIONS: usize = 16;

pub struct AgentRuntime<P> {
    provider: P,
    session: SessionStore,
    tools: HashMap<String, Box<dyn Tool>>,
    cwd: PathBuf,
    model: ModelId,
    api: String,
    system_prompt: Option<String>,
    thinking_level: ThinkingLevel,
    max_tool_iterations: usize,
    abort_handle: RuntimeAbortHandle,
}

impl<P> AgentRuntime<P>
where
    P: ProviderClient,
{
    #[must_use]
    pub fn new(
        provider: P,
        session: SessionStore,
        model: ModelId,
        tools: Vec<Box<dyn Tool>>,
    ) -> Self {
        let api = model.provider.0.clone();
        Self::with_api(provider, session, model, tools, api)
    }

    #[must_use]
    pub fn with_api(
        provider: P,
        session: SessionStore,
        model: ModelId,
        tools: Vec<Box<dyn Tool>>,
        api: impl Into<String>,
    ) -> Self {
        let cwd = PathBuf::from(session.header().cwd.clone());
        Self {
            provider,
            session,
            tools: tools_by_name(tools),
            cwd,
            model,
            api: api.into(),
            system_prompt: None,
            thinking_level: ThinkingLevel::Medium,
            max_tool_iterations: DEFAULT_MAX_TOOL_ITERATIONS,
            abort_handle: RuntimeAbortHandle::default(),
        }
    }

    #[must_use]
    pub fn session(&self) -> &SessionStore {
        &self.session
    }

    #[must_use]
    pub fn session_mut(&mut self) -> &mut SessionStore {
        &mut self.session
    }

    #[must_use]
    pub fn model(&self) -> &ModelId {
        &self.model
    }

    #[must_use]
    pub const fn thinking_level(&self) -> ThinkingLevel {
        self.thinking_level
    }

    #[must_use]
    pub fn system_prompt(&self) -> Option<&str> {
        self.system_prompt.as_deref()
    }

    pub fn set_system_prompt(&mut self, system_prompt: Option<String>) {
        self.system_prompt = system_prompt;
    }

    pub const fn set_thinking_level(&mut self, thinking_level: ThinkingLevel) {
        self.thinking_level = thinking_level;
    }

    pub const fn set_max_tool_iterations(&mut self, max_tool_iterations: usize) {
        self.max_tool_iterations = max_tool_iterations;
    }

    pub fn abort(&self) {
        self.abort_handle.abort();
    }

    #[must_use]
    pub fn abort_handle(&self) -> RuntimeAbortHandle {
        self.abort_handle.clone()
    }

    /// Sends a user prompt through the provider-independent runtime loop.
    ///
    /// # Errors
    ///
    /// Returns [`RuntimeError`] when session persistence fails, the provider stream fails, the
    /// prompt is aborted, or the tool loop exceeds the configured iteration limit.
    pub async fn prompt(
        &mut self,
        text: impl Into<String> + Send,
    ) -> Result<Vec<RuntimeEvent>, RuntimeError> {
        self.prompt_with_event_sink(text, |_| Ok(())).await
    }

    /// Sends a user prompt and invokes `sink` for each runtime event as it is produced.
    ///
    /// # Errors
    ///
    /// Returns [`RuntimeError`] when session persistence fails, the provider stream fails, the
    /// prompt is aborted, the sink returns an error, or the tool loop exceeds the configured
    /// iteration limit.
    pub async fn prompt_with_event_sink<F>(
        &mut self,
        text: impl Into<String> + Send,
        mut sink: F,
    ) -> Result<Vec<RuntimeEvent>, RuntimeError>
    where
        F: FnMut(&RuntimeEvent) -> Result<(), RuntimeError> + Send,
    {
        self.check_aborted()?;
        let timestamp = timestamp();
        self.append_message(AiMessage::User(UserMessage {
            content: UserContent::Text(text.into()),
            timestamp,
        }))?;

        let mut events = Vec::new();
        let mut tool_iterations = 0;

        loop {
            self.check_aborted()?;
            let turn = self.collect_provider_turn(&mut sink).await?;
            let has_tool_calls = !turn.tool_calls.is_empty();

            if has_tool_calls && tool_iterations >= self.max_tool_iterations {
                return Err(RuntimeError::MaxToolIterations {
                    max: self.max_tool_iterations,
                });
            }

            self.append_assistant_message(turn.assistant_content, turn.stop_reason, turn.usage)?;
            events.extend(turn.events);

            if !has_tool_calls {
                break;
            }

            tool_iterations += 1;

            for tool_call in turn.tool_calls {
                self.check_aborted()?;
                let result = self.execute_tool_call(&tool_call).await?;
                emit_event(
                    &mut events,
                    &mut sink,
                    RuntimeEvent::ToolResult {
                        result: result.clone(),
                    },
                )?;
                self.append_tool_result(&result)?;
            }
        }

        Ok(events)
    }

    async fn collect_provider_turn<F>(&self, sink: &mut F) -> Result<ProviderTurn, RuntimeError>
    where
        F: FnMut(&RuntimeEvent) -> Result<(), RuntimeError> + Send,
    {
        let request = ProviderRequest {
            model: self.model.clone(),
            system_prompt: self.system_prompt.clone(),
            messages: self.session.active_messages()?,
            tools: self.tool_definitions(),
            thinking_level: Some(self.thinking_level),
        };
        let mut stream = self.provider.stream(request).await?;
        let mut assistant_content = Vec::new();
        let mut events = Vec::new();
        let mut tool_calls = Vec::new();
        let mut tool_call_ids = HashSet::new();
        let mut assistant_tool_call_ids = HashSet::new();
        let mut stop_reason = StopReason::Stop;
        let mut usage = None;

        while let Some(event) = self.next_provider_event(&mut stream).await? {
            self.check_aborted()?;
            match event {
                AiStreamEvent::TextDelta { text } => {
                    push_text_content(&mut assistant_content, &text);
                    emit_event(&mut events, sink, RuntimeEvent::AssistantText { text })?;
                }
                AiStreamEvent::ThinkingDelta { text } => {
                    push_thinking_content(&mut assistant_content, &text);
                    emit_event(&mut events, sink, RuntimeEvent::AssistantThinking { text })?;
                }
                AiStreamEvent::Content { content } => {
                    collect_tool_calls_from_content(
                        &content,
                        &mut tool_calls,
                        &mut tool_call_ids,
                        &mut assistant_content,
                        &mut assistant_tool_call_ids,
                        &mut events,
                        sink,
                    )?;
                    emit_event(
                        &mut events,
                        sink,
                        RuntimeEvent::AssistantContent { content },
                    )?;
                }
                AiStreamEvent::ToolCall(tool_call) => {
                    emit_event(
                        &mut events,
                        sink,
                        RuntimeEvent::ToolCall {
                            call: tool_call.clone(),
                        },
                    )?;
                    push_assistant_content_part(
                        &mut assistant_content,
                        &mut assistant_tool_call_ids,
                        AssistantContentPart::ToolCall(tool_call.clone()),
                    );
                    push_unique_tool_call(&mut tool_calls, &mut tool_call_ids, tool_call);
                }
                AiStreamEvent::Usage { usage: event_usage } => {
                    usage = Some(event_usage);
                }
                AiStreamEvent::Stop { reason } => {
                    stop_reason = reason;
                    emit_event(
                        &mut events,
                        sink,
                        RuntimeEvent::Stop {
                            reason: stop_reason.clone(),
                        },
                    )?;
                }
            }
        }

        Ok(ProviderTurn {
            assistant_content,
            events,
            stop_reason,
            usage,
            tool_calls,
        })
    }

    async fn next_provider_event(
        &self,
        stream: &mut ProviderEventStream,
    ) -> Result<Option<AiStreamEvent>, RuntimeError> {
        let abort_handle = self.abort_handle.clone();
        tokio::select! {
            event = stream.next() => event.transpose().map_err(RuntimeError::Provider),
            () = abort_handle.cancelled() => {
                abort_handle.clear();
                Err(RuntimeError::Aborted)
            }
        }
    }

    async fn execute_tool_call(&self, tool_call: &ToolCall) -> Result<ToolResult, RuntimeError> {
        let abort_handle = self.abort_handle.clone();
        tokio::select! {
            result = tool_loop::execute_tool_call(&self.tools, &self.cwd, tool_call) => Ok(result),
            () = abort_handle.cancelled() => {
                abort_handle.clear();
                Err(RuntimeError::Aborted)
            }
        }
    }

    fn append_assistant_message(
        &mut self,
        content: Vec<AssistantContentPart>,
        stop_reason: StopReason,
        usage: Option<Usage>,
    ) -> Result<(), RuntimeError> {
        self.append_message(AiMessage::Assistant(AssistantMessage {
            content,
            api: self.api.clone(),
            provider: self.model.provider.0.clone(),
            model: self.model.id.clone(),
            response_model: None,
            response_id: None,
            diagnostics: Vec::new(),
            usage: usage.unwrap_or_else(zero_usage),
            stop_reason,
            error_message: None,
            timestamp: timestamp(),
        }))?;
        Ok(())
    }

    fn append_tool_result(&mut self, result: &ToolResult) -> Result<(), RuntimeError> {
        self.append_message(AiMessage::ToolResult(ToolResultMessage {
            tool_call_id: result.call_id.clone(),
            tool_name: result.name.clone(),
            content: vec![ToolResultContentPart::Text {
                text: result.content.clone(),
                text_signature: None,
            }],
            details: None,
            is_error: !result.success,
            timestamp: timestamp(),
        }))?;
        Ok(())
    }

    fn append_message(&mut self, message: AiMessage) -> Result<(), RuntimeError> {
        let entry = MessageEntry {
            id: new_entry_id(),
            parent_id: latest_entry_id(self.session.entries()).map(ToOwned::to_owned),
            timestamp: entry_timestamp(),
            message,
        };
        self.session.append(SessionEntry::Message(entry))?;
        Ok(())
    }

    fn tool_definitions(&self) -> Vec<ToolDefinition> {
        let mut definitions = self
            .tools
            .values()
            .map(|tool| tool.definition())
            .collect::<Vec<_>>();
        definitions.sort_by(|left, right| left.name.cmp(&right.name));
        definitions
    }

    fn check_aborted(&self) -> Result<(), RuntimeError> {
        if self.abort_handle.is_aborted() {
            self.abort_handle.clear();
            return Err(RuntimeError::Aborted);
        }
        Ok(())
    }
}

#[derive(Debug)]
struct ProviderTurn {
    assistant_content: Vec<AssistantContentPart>,
    events: Vec<RuntimeEvent>,
    stop_reason: StopReason,
    usage: Option<Usage>,
    tool_calls: Vec<ToolCall>,
}

fn tools_by_name(tools: Vec<Box<dyn Tool>>) -> HashMap<String, Box<dyn Tool>> {
    tools
        .into_iter()
        .map(|tool| (tool.name().to_owned(), tool))
        .collect()
}

fn collect_tool_calls_from_content(
    content: &[AssistantContentPart],
    tool_calls: &mut Vec<ToolCall>,
    tool_call_ids: &mut HashSet<String>,
    assistant_content: &mut Vec<AssistantContentPart>,
    assistant_tool_call_ids: &mut HashSet<String>,
    events: &mut Vec<RuntimeEvent>,
    sink: &mut impl FnMut(&RuntimeEvent) -> Result<(), RuntimeError>,
) -> Result<(), RuntimeError> {
    for part in content {
        if let AssistantContentPart::ToolCall(tool_call) = part {
            emit_event(
                events,
                sink,
                RuntimeEvent::ToolCall {
                    call: tool_call.clone(),
                },
            )?;
            push_unique_tool_call(tool_calls, tool_call_ids, tool_call.clone());
        }

        push_assistant_content_part(assistant_content, assistant_tool_call_ids, part.clone());
    }

    Ok(())
}

fn push_assistant_content_part(
    assistant_content: &mut Vec<AssistantContentPart>,
    assistant_tool_call_ids: &mut HashSet<String>,
    part: AssistantContentPart,
) {
    if let AssistantContentPart::ToolCall(tool_call) = &part {
        if !assistant_tool_call_ids.insert(tool_call.id.clone()) {
            return;
        }
    }

    assistant_content.push(part);
}

fn push_unique_tool_call(
    tool_calls: &mut Vec<ToolCall>,
    tool_call_ids: &mut HashSet<String>,
    tool_call: ToolCall,
) {
    if tool_call_ids.insert(tool_call.id.clone()) {
        tool_calls.push(tool_call);
    }
}

fn emit_event(
    events: &mut Vec<RuntimeEvent>,
    sink: &mut impl FnMut(&RuntimeEvent) -> Result<(), RuntimeError>,
    event: RuntimeEvent,
) -> Result<(), RuntimeError> {
    sink(&event)?;
    events.push(event);
    Ok(())
}

fn push_text_content(content: &mut Vec<AssistantContentPart>, text: &str) {
    if let Some(AssistantContentPart::Text {
        text: existing_text,
        text_signature: None,
    }) = content.last_mut()
    {
        existing_text.push_str(text);
        return;
    }

    content.push(AssistantContentPart::Text {
        text: text.to_owned(),
        text_signature: None,
    });
}

fn push_thinking_content(content: &mut Vec<AssistantContentPart>, text: &str) {
    if let Some(AssistantContentPart::Thinking {
        thinking,
        thinking_signature: None,
        redacted: None,
    }) = content.last_mut()
    {
        thinking.push_str(text);
        return;
    }

    content.push(AssistantContentPart::Thinking {
        thinking: text.to_owned(),
        thinking_signature: None,
        redacted: None,
    });
}

fn latest_entry_id(entries: &[SessionEntry]) -> Option<&str> {
    entries.iter().rev().find_map(entry_id)
}

fn entry_id(entry: &SessionEntry) -> Option<&str> {
    match entry {
        SessionEntry::Session(_) => None,
        SessionEntry::Message(entry) => Some(entry.id.as_str()),
        SessionEntry::ModelChange(entry) => Some(entry.id.as_str()),
        SessionEntry::ThinkingLevelChange(entry) => Some(entry.id.as_str()),
        SessionEntry::SessionInfo(entry) => Some(entry.id.as_str()),
    }
}

fn zero_usage() -> Usage {
    Usage {
        input: 0,
        output: 0,
        cache_read: 0,
        cache_write: 0,
        total_tokens: 0,
        cost: UsageCost {
            input: 0.0,
            output: 0.0,
            cache_read: 0.0,
            cache_write: 0.0,
            total: 0.0,
        },
    }
}

fn new_entry_id() -> String {
    format!("entry-{}", Uuid::new_v4())
}

fn entry_timestamp() -> String {
    timestamp().to_string()
}

fn timestamp() -> u64 {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    u64::try_from(millis).unwrap_or(u64::MAX)
}
