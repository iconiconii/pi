#![forbid(unsafe_code)]

#[derive(Debug, Clone, Eq, PartialEq)]
pub struct SelectorState<T> {
    items: Vec<T>,
    filtered_indices: Vec<usize>,
    query: String,
    selected: usize,
    viewport_offset: usize,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct SelectorVisibleRow<'a, T> {
    pub backing_index: usize,
    pub item: &'a T,
    pub selected: bool,
}

impl<T> SelectorState<T> {
    #[must_use]
    pub fn new(items: Vec<T>) -> Self {
        let filtered_indices = (0..items.len()).collect();
        Self {
            items,
            filtered_indices,
            query: String::new(),
            selected: 0,
            viewport_offset: 0,
        }
    }

    #[must_use]
    pub fn items(&self) -> &[T] {
        &self.items
    }

    #[must_use]
    pub fn filtered_indices(&self) -> &[usize] {
        &self.filtered_indices
    }

    #[must_use]
    pub fn query(&self) -> &str {
        &self.query
    }

    #[must_use]
    pub const fn selected(&self) -> usize {
        self.selected
    }

    #[must_use]
    pub const fn viewport_offset(&self) -> usize {
        self.viewport_offset
    }

    #[must_use]
    pub fn selected_backing_index(&self) -> Option<usize> {
        self.filtered_indices.get(self.selected).copied()
    }

    pub fn set_query<F>(&mut self, query: impl Into<String>, label: F)
    where
        F: FnMut(&T) -> &str,
    {
        self.query = query.into();
        self.refilter(label);
    }

    pub fn push_query_char<F>(&mut self, character: char, label: F)
    where
        F: FnMut(&T) -> &str,
    {
        self.query.push(character);
        self.refilter(label);
    }

    pub fn delete_query_backward<F>(&mut self, label: F)
    where
        F: FnMut(&T) -> &str,
    {
        let _ = self.query.pop();
        self.refilter(label);
    }

    pub fn clear_query<F>(&mut self, label: F)
    where
        F: FnMut(&T) -> &str,
    {
        self.query.clear();
        self.refilter(label);
    }

    pub fn move_up(&mut self, visible_height: usize) {
        self.move_selection_to(self.selected.saturating_sub(1), visible_height);
    }

    pub fn move_down(&mut self, visible_height: usize) {
        self.move_selection_to(self.selected.saturating_add(1), visible_height);
    }

    pub fn move_page_up(&mut self, visible_height: usize) {
        self.move_selection_to(self.selected.saturating_sub(visible_height), visible_height);
    }

    pub fn move_page_down(&mut self, visible_height: usize) {
        self.move_selection_to(self.selected.saturating_add(visible_height), visible_height);
    }

    pub fn move_home(&mut self, visible_height: usize) {
        self.move_selection_to(0, visible_height);
    }

    pub fn move_end(&mut self, visible_height: usize) {
        self.move_selection_to(
            self.filtered_indices.len().saturating_sub(1),
            visible_height,
        );
    }

    #[must_use]
    pub fn visible_backing_indices(&self, height: usize) -> Vec<usize> {
        self.visible_rows(height)
            .into_iter()
            .map(|row| row.backing_index)
            .collect()
    }

    #[must_use]
    pub fn visible_rows(&self, height: usize) -> Vec<SelectorVisibleRow<'_, T>> {
        if height == 0 || self.filtered_indices.is_empty() {
            return Vec::new();
        }

        let start = self.visible_start(height);
        let end = start
            .saturating_add(height)
            .min(self.filtered_indices.len());

        self.filtered_indices[start..end]
            .iter()
            .enumerate()
            .map(|(offset, backing_index)| SelectorVisibleRow {
                backing_index: *backing_index,
                item: &self.items[*backing_index],
                selected: start + offset == self.selected,
            })
            .collect()
    }

    fn refilter<F>(&mut self, mut label: F)
    where
        F: FnMut(&T) -> &str,
    {
        let previous_selected = self.selected;
        let previous_backing_index = self.selected_backing_index();
        let needle = self.query.as_str();

        self.filtered_indices.clear();
        self.filtered_indices.reserve(self.items.len());
        for (index, item) in self.items.iter().enumerate() {
            if needle.is_empty() || contains_ascii_case_insensitive(label(item), needle) {
                self.filtered_indices.push(index);
            }
        }

        self.selected = if let Some(backing_index) = previous_backing_index {
            self.filtered_indices
                .iter()
                .position(|index| *index == backing_index)
                .unwrap_or_else(|| {
                    previous_selected.min(self.filtered_indices.len().saturating_sub(1))
                })
        } else {
            0
        };
        self.clamp_viewport_offset();
    }

    fn move_selection_to(&mut self, selected: usize, visible_height: usize) {
        if self.filtered_indices.is_empty() {
            self.selected = 0;
            self.viewport_offset = 0;
            return;
        }

        self.selected = selected.min(self.filtered_indices.len() - 1);
        self.sync_viewport_for_height(visible_height);
    }

    fn sync_viewport_for_height(&mut self, visible_height: usize) {
        if visible_height == 0 {
            self.viewport_offset = self.selected;
            return;
        }

        if self.selected < self.viewport_offset {
            self.viewport_offset = self.selected;
        } else if self.selected >= self.viewport_offset.saturating_add(visible_height) {
            self.viewport_offset = self
                .selected
                .saturating_add(1)
                .saturating_sub(visible_height);
        }
        self.clamp_viewport_offset();
    }

    fn visible_start(&self, height: usize) -> usize {
        let max_start = self.filtered_indices.len().saturating_sub(height);
        let mut start = self.viewport_offset.min(max_start);
        if self.selected < start {
            start = self.selected;
        } else if self.selected >= start.saturating_add(height) {
            start = self.selected.saturating_add(1).saturating_sub(height);
        }
        start.min(max_start)
    }

    fn clamp_viewport_offset(&mut self) {
        if self.filtered_indices.is_empty() {
            self.selected = 0;
            self.viewport_offset = 0;
            return;
        }

        self.selected = self.selected.min(self.filtered_indices.len() - 1);
        self.viewport_offset = self.viewport_offset.min(self.filtered_indices.len() - 1);
    }
}

fn contains_ascii_case_insensitive(haystack: &str, needle: &str) -> bool {
    let haystack = haystack.as_bytes();
    let needle = needle.as_bytes();
    if needle.is_empty() {
        return true;
    }
    if needle.len() > haystack.len() {
        return false;
    }

    haystack
        .windows(needle.len())
        .any(|window| ascii_bytes_equal_ignore_case(window, needle))
}

fn ascii_bytes_equal_ignore_case(left: &[u8], right: &[u8]) -> bool {
    left.iter()
        .zip(right)
        .all(|(left, right)| left.eq_ignore_ascii_case(right))
}
