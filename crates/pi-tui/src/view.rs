#![forbid(unsafe_code)]

use std::fmt::Write as _;

use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph, Wrap},
};

use crate::{
    app::{PromptState, TuiApp},
    transcript::TranscriptEntry,
};

pub fn render_app(frame: &mut Frame<'_>, app: &TuiApp) {
    let area = frame.area();
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Min(1),
            Constraint::Length(3),
            Constraint::Length(3),
        ])
        .split(area);

    let transcript = Paragraph::new(transcript_text(app))
        .block(Block::default().title("Transcript").borders(Borders::ALL))
        .wrap(Wrap { trim: false });
    frame.render_widget(transcript, chunks[0]);

    let input = Paragraph::new(app.input().text().to_owned())
        .block(Block::default().title("Input").borders(Borders::ALL))
        .wrap(Wrap { trim: false });
    frame.render_widget(input, chunks[1]);

    let footer = Paragraph::new(vec![status_line(app), footer_line(app)])
        .block(Block::default().borders(Borders::TOP));
    frame.render_widget(footer, chunks[2]);
}

fn transcript_text(app: &TuiApp) -> String {
    let entries = app.transcript().entries();
    if entries.is_empty() {
        return "No messages yet".to_owned();
    }

    let mut text = String::new();
    for (index, entry) in entries.iter().enumerate() {
        if index > 0 {
            text.push('\n');
        }
        write_entry(entry, &mut text);
    }

    text
}

fn write_entry(entry: &TranscriptEntry, output: &mut String) {
    match entry {
        TranscriptEntry::User { text } => {
            let _ = write!(output, "You: {text}");
        }
        TranscriptEntry::Assistant { text } => {
            let _ = write!(output, "Assistant: {text}");
        }
        TranscriptEntry::Thinking { text } => {
            let _ = write!(output, "Thinking: {text}");
        }
        TranscriptEntry::ToolCall { id, name } => {
            let _ = write!(output, "Tool call {name} ({id})");
        }
        TranscriptEntry::ToolResult { id, text } => {
            let _ = write!(output, "Tool result {id}: {text}");
        }
        TranscriptEntry::Error { message } => {
            let _ = write!(output, "Error: {message}");
        }
    }
}

fn status_line(app: &TuiApp) -> Line<'static> {
    let status = match app.state() {
        PromptState::Idle => "Idle",
        PromptState::Running => "Running",
        PromptState::Aborting => "Aborting",
        PromptState::Error => "Error",
        PromptState::Exiting => "Exiting",
    };
    let color = match app.state() {
        PromptState::Idle => Color::Green,
        PromptState::Running | PromptState::Aborting => Color::Yellow,
        PromptState::Error => Color::Red,
        PromptState::Exiting => Color::Blue,
    };

    Line::from(vec![
        Span::styled(
            status.to_owned(),
            Style::default().fg(color).add_modifier(Modifier::BOLD),
        ),
        Span::raw("  "),
        Span::raw(format!("{}/{}", app.provider_id(), app.model_id())),
    ])
}

fn footer_line(_app: &TuiApp) -> Line<'static> {
    Line::from("Enter submit | Shift+Enter newline | Esc abort | Ctrl+D quit")
        .style(Style::default().fg(Color::DarkGray))
}
