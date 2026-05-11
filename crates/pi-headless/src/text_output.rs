#![forbid(unsafe_code)]

use std::io;

use pi_agent_runtime::RuntimeEvent;

use crate::{HeadlessError, HeadlessWriter};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TextOutputStatus {
    Success,
    Failure,
}

/// Writes the final assistant text stream to stdout.
///
/// Only [`RuntimeEvent::AssistantText`] payloads are emitted; all other events are ignored for
/// text mode.
///
/// # Errors
///
/// Returns any I/O error produced while writing stdout.
pub fn write_final_assistant_text(
    writer: &mut impl HeadlessWriter,
    events: &[RuntimeEvent],
) -> io::Result<TextOutputStatus> {
    let final_turn_start = events
        .iter()
        .rposition(|event| {
            matches!(
                event,
                RuntimeEvent::ToolCall { .. } | RuntimeEvent::ToolResult { .. }
            )
        })
        .map_or(0, |index| index + 1);

    for event in &events[final_turn_start..] {
        if let RuntimeEvent::AssistantText { text } = event {
            writer.stdout(text.as_bytes())?;
        }
    }

    Ok(TextOutputStatus::Success)
}

/// Writes a human-readable headless error to stderr and reports failure.
///
/// # Errors
///
/// Returns any I/O error produced while writing stderr.
pub fn write_error(
    writer: &mut impl HeadlessWriter,
    error: &HeadlessError,
) -> io::Result<TextOutputStatus> {
    writer.stderr(error.to_string().as_bytes())?;
    writer.stderr(b"\n")?;

    Ok(TextOutputStatus::Failure)
}
