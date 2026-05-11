#![forbid(unsafe_code)]

use unicode_width::UnicodeWidthChar;

use crate::transcript::{Transcript, TranscriptEntry};

#[derive(Debug, Clone, Eq, PartialEq)]
pub struct TranscriptViewport {
    follow_tail: bool,
    scroll_offset_lines: usize,
    top_lines_down: Option<usize>,
}

impl Default for TranscriptViewport {
    fn default() -> Self {
        Self {
            follow_tail: true,
            scroll_offset_lines: 0,
            top_lines_down: None,
        }
    }
}

impl TranscriptViewport {
    #[must_use]
    pub const fn is_following_tail(&self) -> bool {
        self.follow_tail
    }

    #[must_use]
    pub const fn scroll_offset_lines(&self) -> usize {
        self.scroll_offset_lines
    }

    pub fn scroll_up(&mut self, lines: usize) {
        if lines == 0 {
            return;
        }
        self.follow_tail = false;

        if let Some(lines_down) = &mut self.top_lines_down {
            *lines_down = lines_down.saturating_sub(lines);
            return;
        }

        self.scroll_offset_lines = self.scroll_offset_lines.saturating_add(lines);
    }

    pub fn scroll_down(&mut self, lines: usize) {
        if lines == 0 {
            return;
        }

        if let Some(lines_down) = &mut self.top_lines_down {
            *lines_down = lines_down.saturating_add(lines);
            return;
        }

        if self.follow_tail {
            return;
        }

        self.scroll_offset_lines = self.scroll_offset_lines.saturating_sub(lines);
        if self.scroll_offset_lines == 0 {
            self.follow_tail = true;
        }
    }

    pub fn scroll_to_top(&mut self) {
        self.follow_tail = false;
        self.scroll_offset_lines = 0;
        self.top_lines_down = Some(0);
    }

    pub fn scroll_to_bottom(&mut self) {
        self.follow_tail = true;
        self.scroll_offset_lines = 0;
        self.top_lines_down = None;
    }

    fn resolve_offset(&mut self, max_offset: usize) -> usize {
        if self.follow_tail {
            self.scroll_offset_lines = 0;
            self.top_lines_down = None;
            return 0;
        }

        if let Some(lines_down) = self.top_lines_down.take() {
            self.scroll_offset_lines = max_offset.saturating_sub(lines_down);
        } else {
            self.scroll_offset_lines = self.scroll_offset_lines.min(max_offset);
        }

        if self.scroll_offset_lines == 0 {
            self.follow_tail = true;
        }

        self.scroll_offset_lines
    }
}

#[derive(Debug, Default, Clone, Eq, PartialEq)]
pub(crate) struct TranscriptRenderCache {
    width: Option<u16>,
    transcript_version: u64,
    entry_versions: Vec<u64>,
    wrapped_entries: Vec<CachedEntry>,
    prefix_line_counts: Vec<usize>,
    fallback_scan_count: usize,
}

impl TranscriptRenderCache {
    #[must_use]
    #[cfg(test)]
    const fn width(&self) -> Option<u16> {
        self.width
    }

    #[must_use]
    #[cfg(test)]
    fn cached_entry_versions(&self) -> &[u64] {
        &self.entry_versions
    }

    #[must_use]
    fn wrapped_line_count(&self) -> usize {
        self.prefix_line_counts.last().copied().unwrap_or(0)
    }

    #[must_use]
    #[cfg(test)]
    const fn fallback_scan_count(&self) -> usize {
        self.fallback_scan_count
    }

    #[must_use]
    pub(crate) fn visible_rows(
        &mut self,
        transcript: &Transcript,
        viewport: &mut TranscriptViewport,
        width: u16,
        height: u16,
    ) -> Vec<String> {
        if height == 0 {
            return Vec::new();
        }

        self.sync(transcript, width);

        if transcript.entries().is_empty() {
            return vec!["No messages yet".to_owned()];
        }

        let total_lines = self.wrapped_line_count();
        if total_lines == 0 {
            return Vec::new();
        }

        let height = usize::from(height);
        let max_offset = total_lines.saturating_sub(height);
        let offset = viewport.resolve_offset(max_offset);
        let end = total_lines.saturating_sub(offset);
        let start = end.saturating_sub(height);

        self.rows_in_range(start, end)
    }

    fn sync(&mut self, transcript: &Transcript, width: u16) {
        if self.width != Some(width) {
            self.rebuild(transcript, width);
            return;
        }

        if self.transcript_version == transcript.version() {
            return;
        }

        let versions = transcript.entry_versions();
        let cached_version_len = self.entry_versions.len();
        let current_version_len = versions.len();
        let changed_index = transcript
            .first_changed_index_since(self.transcript_version)
            .map_or_else(
                || self.scan_changed_index(versions),
                |index| index.min(cached_version_len).min(current_version_len),
            );

        self.entry_versions.truncate(changed_index);
        self.wrapped_entries.truncate(changed_index);
        self.prefix_line_counts.truncate(changed_index + 1);

        for (entry, version) in transcript.entries()[changed_index..]
            .iter()
            .zip(&versions[changed_index..])
        {
            self.entry_versions.push(*version);
            self.wrapped_entries.push(wrap_entry(entry, width));
        }

        self.rebuild_prefix_from(changed_index);
        self.transcript_version = transcript.version();
    }

    fn scan_changed_index(&mut self, versions: &[u64]) -> usize {
        self.fallback_scan_count = self.fallback_scan_count.saturating_add(1);
        self.entry_versions
            .iter()
            .zip(versions.iter())
            .position(|(cached, current)| cached != current)
            .unwrap_or_else(|| self.entry_versions.len().min(versions.len()))
    }

    fn rebuild(&mut self, transcript: &Transcript, width: u16) {
        self.width = Some(width);
        self.transcript_version = transcript.version();
        self.entry_versions = transcript.entry_versions().to_vec();
        self.wrapped_entries = transcript
            .entries()
            .iter()
            .map(|entry| wrap_entry(entry, width))
            .collect();
        self.prefix_line_counts.clear();
        self.prefix_line_counts.push(0);
        self.rebuild_prefix_from(0);
    }

    fn rebuild_prefix_from(&mut self, start_index: usize) {
        if self.prefix_line_counts.is_empty() {
            self.prefix_line_counts.push(0);
        }
        if self.prefix_line_counts.len() < start_index + 1 {
            self.prefix_line_counts.resize(start_index + 1, 0);
        }

        for index in start_index..self.wrapped_entries.len() {
            let previous = self.prefix_line_counts[index];
            let next = previous.saturating_add(self.wrapped_entries[index].lines.len());
            if self.prefix_line_counts.len() == index + 1 {
                self.prefix_line_counts.push(next);
            } else {
                self.prefix_line_counts[index + 1] = next;
            }
        }
        self.prefix_line_counts
            .truncate(self.wrapped_entries.len() + 1);
    }

    fn rows_in_range(&self, start: usize, end: usize) -> Vec<String> {
        if start >= end {
            return Vec::new();
        }

        let start_entry = self
            .prefix_line_counts
            .partition_point(|line_count| *line_count <= start)
            .saturating_sub(1);
        let mut rows = Vec::with_capacity(end - start);

        for entry_index in start_entry..self.wrapped_entries.len() {
            let entry_start = self.prefix_line_counts[entry_index];
            if entry_start >= end {
                break;
            }

            for (line_index, line) in self.wrapped_entries[entry_index].lines.iter().enumerate() {
                let absolute_line = entry_start + line_index;
                if absolute_line >= end {
                    break;
                }
                if absolute_line >= start {
                    rows.push(line.clone());
                }
            }
        }

        rows
    }
}

#[derive(Debug, Default, Clone, Eq, PartialEq)]
struct CachedEntry {
    lines: Vec<String>,
}

fn wrap_entry(entry: &TranscriptEntry, width: u16) -> CachedEntry {
    let logical = format_entry(entry);
    let mut lines = Vec::new();
    for line in logical.split('\n') {
        lines.extend(wrap_line(line, width));
    }
    CachedEntry { lines }
}

fn format_entry(entry: &TranscriptEntry) -> String {
    match entry {
        TranscriptEntry::User { text } => format!("You: {text}"),
        TranscriptEntry::Assistant { text } => format!("Assistant: {text}"),
        TranscriptEntry::Thinking { text } => format!("Thinking: {text}"),
        TranscriptEntry::ToolCall { id, name } => format!("Tool call {name} ({id})"),
        TranscriptEntry::ToolResult { id, text } => format!("Tool result {id}: {text}"),
        TranscriptEntry::Error { message } => format!("Error: {message}"),
    }
}

fn wrap_line(line: &str, width: u16) -> Vec<String> {
    let width = usize::from(width.max(1));
    if line.is_empty() {
        return vec![String::new()];
    }

    let mut lines = Vec::new();
    let mut current = String::new();
    let mut current_width = 0;

    for character in line.chars() {
        let character_width = character.width().unwrap_or(0);
        if current_width > 0 && current_width + character_width > width {
            lines.push(current);
            current = String::new();
            current_width = 0;
        }

        current.push(character);
        current_width += character_width;

        if current_width >= width {
            lines.push(current);
            current = String::new();
            current_width = 0;
        }
    }

    if !current.is_empty() {
        lines.push(current);
    }

    lines
}

#[cfg(test)]
mod tests {
    use super::{TranscriptRenderCache, TranscriptViewport};
    use crate::transcript::{Transcript, TranscriptEntry};

    #[test]
    fn cache_invalidates_when_width_changes() {
        let mut transcript = Transcript::default();
        transcript.push(TranscriptEntry::Assistant {
            text: "this line is deliberately long enough to wrap differently".to_owned(),
        });
        let mut viewport = TranscriptViewport::default();
        let mut cache = TranscriptRenderCache::default();

        let _ = cache.visible_rows(&transcript, &mut viewport, 80, 20);
        let wide_count = cache.wrapped_line_count();
        let _ = cache.visible_rows(&transcript, &mut viewport, 20, 20);
        let narrow_count = cache.wrapped_line_count();

        assert_eq!(cache.width(), Some(20));
        assert!(narrow_count > wide_count);
    }

    #[test]
    fn appending_assistant_delta_invalidates_only_last_entry() {
        let mut transcript = Transcript::default();
        transcript.push(TranscriptEntry::User {
            text: "hello".to_owned(),
        });
        transcript.append_assistant_text("hel");
        let mut viewport = TranscriptViewport::default();
        let mut cache = TranscriptRenderCache::default();

        let _ = cache.visible_rows(&transcript, &mut viewport, 80, 20);
        let initial_transcript_versions = transcript.entry_versions().to_vec();
        let initial_cache_versions = cache.cached_entry_versions().to_vec();

        transcript.append_assistant_text("lo");
        let _ = cache.visible_rows(&transcript, &mut viewport, 80, 20);

        assert_eq!(transcript.entries().len(), 2);
        assert_eq!(
            transcript.entry_versions()[0],
            initial_transcript_versions[0]
        );
        assert_ne!(
            transcript.entry_versions()[1],
            initial_transcript_versions[1]
        );
        assert_eq!(cache.cached_entry_versions()[0], initial_cache_versions[0]);
        assert_ne!(cache.cached_entry_versions()[1], initial_cache_versions[1]);
    }

    #[test]
    fn appending_delta_after_large_cache_does_not_fallback_scan() {
        let mut transcript = Transcript::default();
        for index in 0..10_000 {
            transcript.push(TranscriptEntry::User {
                text: format!("entry {index}"),
            });
        }
        transcript.append_assistant_text("streaming");
        let mut viewport = TranscriptViewport::default();
        let mut cache = TranscriptRenderCache::default();

        let _ = cache.visible_rows(&transcript, &mut viewport, 80, 20);
        let initial_versions = cache.cached_entry_versions().to_vec();

        transcript.append_assistant_text(" delta");
        let _ = cache.visible_rows(&transcript, &mut viewport, 80, 20);

        assert_eq!(cache.fallback_scan_count(), 0);
        assert_eq!(
            &cache.cached_entry_versions()[..10_000],
            &initial_versions[..10_000]
        );
        assert_ne!(
            cache.cached_entry_versions()[10_000],
            initial_versions[10_000]
        );
    }

    #[test]
    fn visible_rows_are_bounded_to_viewport_height() {
        let mut transcript = Transcript::default();
        for index in 0..1_000 {
            transcript.push(TranscriptEntry::User {
                text: format!("entry {index}"),
            });
        }
        let mut viewport = TranscriptViewport::default();
        let mut cache = TranscriptRenderCache::default();

        let rows = cache.visible_rows(&transcript, &mut viewport, 80, 20);

        assert!(rows.len() <= 20);
        assert!(rows.iter().any(|row| row.contains("entry 999")));
        assert!(!rows.iter().any(|row| row.contains("entry 0")));
    }
}
