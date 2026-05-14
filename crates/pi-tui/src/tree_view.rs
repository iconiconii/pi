#![forbid(unsafe_code)]

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeSelectorRow {
    entry_id: String,
    label: String,
    detail: String,
    display_line: String,
    depth: usize,
    on_active_path: bool,
}

impl TreeSelectorRow {
    #[must_use]
    pub fn new(
        entry_id: impl Into<String>,
        label: impl Into<String>,
        detail: impl Into<String>,
        depth: usize,
        on_active_path: bool,
    ) -> Self {
        let label = label.into();
        let detail = detail.into();
        let active = if on_active_path { "*" } else { " " };
        let display_line = format!("{}{active} {label}  {detail}", "  ".repeat(depth));

        Self {
            entry_id: entry_id.into(),
            label,
            detail,
            display_line,
            depth,
            on_active_path,
        }
    }

    #[must_use]
    pub fn entry_id(&self) -> &str {
        &self.entry_id
    }

    #[must_use]
    pub fn label(&self) -> &str {
        &self.label
    }

    #[must_use]
    pub fn detail(&self) -> &str {
        &self.detail
    }

    #[must_use]
    pub fn display_line(&self) -> &str {
        &self.display_line
    }

    #[must_use]
    pub const fn depth(&self) -> usize {
        self.depth
    }

    #[must_use]
    pub const fn on_active_path(&self) -> bool {
        self.on_active_path
    }
}
