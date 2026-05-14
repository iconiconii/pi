#![forbid(unsafe_code)]

use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, Paragraph, Wrap},
};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::{
    app::{PromptState, SelectorOverlay, TreeSelectorOverlay, TuiApp},
    auth_setup::AuthSetupOverlay,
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

    let transcript_area = chunks[0];
    let transcript_rows = app.visible_transcript_rows(
        transcript_area.width.saturating_sub(2),
        transcript_area.height.saturating_sub(2),
    );
    let transcript_lines = transcript_rows
        .into_iter()
        .map(Line::from)
        .collect::<Vec<Line<'static>>>();
    let transcript = Paragraph::new(transcript_lines)
        .block(Block::default().title("Transcript").borders(Borders::ALL))
        .wrap(Wrap { trim: false });
    frame.render_widget(transcript, transcript_area);

    let input = Paragraph::new(app.input().text().to_owned())
        .block(Block::default().title("Input").borders(Borders::ALL))
        .wrap(Wrap { trim: false });
    frame.render_widget(input, chunks[1]);

    let footer = Paragraph::new(vec![status_line(app), footer_line(app)])
        .block(Block::default().borders(Borders::TOP));
    frame.render_widget(footer, chunks[2]);

    if let Some(selector) = app.selector_overlay() {
        render_selector_overlay(frame, selector);
    }
    if let Some(selector) = app.tree_selector_overlay() {
        render_tree_selector_overlay(frame, selector);
    }
    if let Some(auth_setup) = app.auth_setup_overlay() {
        render_auth_setup_overlay(frame, auth_setup);
    }
}

fn status_line(app: &TuiApp) -> Line<'static> {
    let status = match app.state() {
        PromptState::Idle => "Idle",
        PromptState::Running => "Running",
        PromptState::Aborting => "Aborting",
        PromptState::Compacting => "Compacting",
        PromptState::CompactionComplete => "Compacted",
        PromptState::CompactionError => "Compaction Error",
        PromptState::Error => "Error",
        PromptState::Exiting => "Exiting",
    };
    let color = match app.state() {
        PromptState::Idle | PromptState::CompactionComplete => Color::Green,
        PromptState::Running | PromptState::Aborting | PromptState::Compacting => Color::Yellow,
        PromptState::Error | PromptState::CompactionError => Color::Red,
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
    Line::from("Enter submit|Esc abort|Ctrl+L login|Ctrl+O logout|Alt+M models|Ctrl+D quit")
        .style(Style::default().fg(Color::DarkGray))
}

fn render_selector_overlay(frame: &mut Frame<'_>, selector: &SelectorOverlay) {
    let area = centered_selector_area(frame.area());
    let inner_width = area.width.saturating_sub(2);
    let row_height = usize::from(area.height.saturating_sub(4));
    let mut lines = Vec::with_capacity(row_height.saturating_add(1));
    let query = format!("Query: {}", selector.state().query());
    lines.push(Line::from(truncate_to_width(&query, inner_width)));

    let rows = selector.state().visible_rows(row_height);
    if rows.is_empty() {
        lines.push(Line::from(truncate_to_width("No matches", inner_width)));
    } else {
        for row in rows {
            let prefix = if row.selected { ">" } else { " " };
            let text = format!("{prefix} {}", row.item.label());
            let style = if row.selected {
                Style::default()
                    .fg(Color::Black)
                    .bg(Color::White)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default()
            };
            lines.push(Line::from(Span::styled(
                truncate_to_width(&text, inner_width),
                style,
            )));
        }
    }

    let paragraph = Paragraph::new(lines).block(
        Block::default()
            .title(selector.title())
            .borders(Borders::ALL),
    );
    frame.render_widget(Clear, area);
    frame.render_widget(paragraph, area);
}

fn render_tree_selector_overlay(frame: &mut Frame<'_>, selector: &TreeSelectorOverlay) {
    let area = centered_selector_area(frame.area());
    let inner_width = area.width.saturating_sub(2);
    let row_height = usize::from(area.height.saturating_sub(4));
    let mut lines = Vec::with_capacity(row_height.saturating_add(1));
    let query = format!("Query: {}", selector.state().query());
    lines.push(Line::from(truncate_to_width(&query, inner_width)));

    let rows = selector.state().visible_rows(row_height);
    if rows.is_empty() {
        lines.push(Line::from(truncate_to_width("No entries", inner_width)));
    } else {
        for row in rows {
            let selected = if row.selected { ">" } else { " " };
            let text = format!("{selected} {}", row.item.display_line());
            let style = if row.selected {
                Style::default()
                    .fg(Color::Black)
                    .bg(Color::White)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default()
            };
            lines.push(Line::from(Span::styled(
                truncate_to_width(&text, inner_width),
                style,
            )));
        }
    }

    let paragraph = Paragraph::new(lines).block(
        Block::default()
            .title(selector.title())
            .borders(Borders::ALL),
    );
    frame.render_widget(Clear, area);
    frame.render_widget(paragraph, area);
}

fn render_auth_setup_overlay(frame: &mut Frame<'_>, overlay: &AuthSetupOverlay) {
    match overlay {
        AuthSetupOverlay::ProviderSelector(_) | AuthSetupOverlay::LogoutSelector(_) => {
            render_auth_provider_selector(frame, overlay);
        }
        AuthSetupOverlay::ApiKeyEntry {
            provider_name,
            secret_input,
            ..
        } => {
            let area = centered_selector_area(frame.area());
            let inner_width = area.width.saturating_sub(2);
            let lines = vec![
                Line::from(truncate_to_width(
                    &format!("Provider: {provider_name}"),
                    inner_width,
                )),
                Line::from(truncate_to_width("API key:", inner_width)),
                Line::from(truncate_to_width(&secret_input.masked(), inner_width)),
                Line::from(truncate_to_width("Enter save | Esc cancel", inner_width))
                    .style(Style::default().fg(Color::DarkGray)),
            ];
            let paragraph = Paragraph::new(lines).block(
                Block::default()
                    .title(overlay.title())
                    .borders(Borders::ALL),
            );
            frame.render_widget(Clear, area);
            frame.render_widget(paragraph, area);
        }
    }
}

fn render_auth_provider_selector(frame: &mut Frame<'_>, overlay: &AuthSetupOverlay) {
    let Some(selector) = overlay.selector_state() else {
        return;
    };
    let area = centered_selector_area(frame.area());
    let inner_width = area.width.saturating_sub(2);
    let row_height = usize::from(area.height.saturating_sub(4));
    let mut lines = Vec::with_capacity(row_height.saturating_add(2));
    let query = format!("Query: {}", selector.query());
    lines.push(Line::from(truncate_to_width(&query, inner_width)));

    let rows = selector.visible_rows(row_height);
    if rows.is_empty() {
        lines.push(Line::from(truncate_to_width("No providers", inner_width)));
    } else {
        for row in rows {
            let prefix = if row.selected { ">" } else { " " };
            let text = format!("{prefix} {}", row.item.display_line());
            let style = if row.selected {
                Style::default()
                    .fg(Color::Black)
                    .bg(Color::White)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default()
            };
            lines.push(Line::from(Span::styled(
                truncate_to_width(&text, inner_width),
                style,
            )));
        }
    }
    lines.push(
        Line::from(truncate_to_width("Enter confirm | Esc cancel", inner_width))
            .style(Style::default().fg(Color::DarkGray)),
    );

    let paragraph = Paragraph::new(lines).block(
        Block::default()
            .title(overlay.title())
            .borders(Borders::ALL),
    );
    frame.render_widget(Clear, area);
    frame.render_widget(paragraph, area);
}

fn centered_selector_area(area: Rect) -> Rect {
    let width = area.width.saturating_sub(2).clamp(1, 72);
    let height = area.height.saturating_sub(2).clamp(1, 16);
    Rect {
        x: area.x + area.width.saturating_sub(width) / 2,
        y: area.y + area.height.saturating_sub(height) / 2,
        width,
        height,
    }
}

fn truncate_to_width(value: &str, width: u16) -> String {
    let width = usize::from(width);
    if value.width() <= width {
        return value.to_owned();
    }

    let mut truncated = String::new();
    let mut used_width = 0;
    for character in value.chars() {
        let character_width = character.width().unwrap_or(0);
        if used_width + character_width > width {
            break;
        }
        truncated.push(character);
        used_width += character_width;
    }
    truncated
}
