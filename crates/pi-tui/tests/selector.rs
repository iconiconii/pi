use pi_tui::selector::SelectorState;

struct Row {
    label: String,
}

impl Row {
    fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
        }
    }
}

#[test]
fn selector_filters_by_query_without_cloning_items() {
    let rows = vec![Row::new("Alpha"), Row::new("echo"), Row::new("Gamma")];
    let mut selector = SelectorState::new(rows);

    selector.push_query_char('A', |row| &row.label);

    assert_eq!(selector.query(), "A");
    assert_eq!(selector.filtered_indices(), &[0, 2]);
    assert_eq!(selector.selected_backing_index(), Some(0));
}

#[test]
fn selector_filters_ascii_case_insensitive_substrings() {
    let rows = vec![
        Row::new("Build ALPHA"),
        Row::new("ship beta"),
        Row::new("plan alphabet"),
    ];
    let mut selector = SelectorState::new(rows);

    selector.set_query("alpha", |row| &row.label);

    assert_eq!(selector.filtered_indices(), &[0, 2]);
}

#[test]
fn selector_preserves_valid_selection_when_query_changes() {
    let rows = vec![
        Row::new("alpha one"),
        Row::new("beta one"),
        Row::new("beta two"),
        Row::new("gamma"),
    ];
    let mut selector = SelectorState::new(rows);

    selector.move_down(10);
    selector.set_query("beta", |row| &row.label);

    assert_eq!(selector.filtered_indices(), &[1, 2]);
    assert_eq!(selector.selected_backing_index(), Some(1));

    selector.move_down(10);
    selector.push_query_char(' ', |row| &row.label);
    selector.push_query_char('t', |row| &row.label);

    assert_eq!(selector.filtered_indices(), &[2]);
    assert_eq!(selector.selected_backing_index(), Some(2));
}

#[test]
fn selector_navigation_wraps_or_clamps_consistently() {
    let rows = vec![Row::new("one"), Row::new("two"), Row::new("three")];
    let mut selector = SelectorState::new(rows);

    selector.move_up(10);
    assert_eq!(selector.selected_backing_index(), Some(0));

    selector.move_down(10);
    selector.move_down(10);
    selector.move_down(10);
    assert_eq!(selector.selected_backing_index(), Some(2));

    selector.move_home(10);
    assert_eq!(selector.selected_backing_index(), Some(0));

    selector.move_end(10);
    assert_eq!(selector.selected_backing_index(), Some(2));
}

#[test]
fn visible_rows_are_bounded() {
    let rows = (0..100)
        .map(|index| Row::new(format!("row {index}")))
        .collect();
    let mut selector = SelectorState::new(rows);

    selector.move_page_down(10);
    let visible = selector.visible_rows(7);

    assert_eq!(visible.len(), 7);
    assert_eq!(visible[0].backing_index, 4);
    assert_eq!(visible[6].backing_index, 10);
}
