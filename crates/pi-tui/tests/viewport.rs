use pi_tui::viewport::TranscriptViewport;

#[test]
fn viewport_starts_following_tail() {
    let viewport = TranscriptViewport::default();

    assert!(viewport.is_following_tail());
    assert_eq!(viewport.scroll_offset_lines(), 0);
}

#[test]
fn scroll_up_disables_follow_tail() {
    let mut viewport = TranscriptViewport::default();

    viewport.scroll_up(3);

    assert!(!viewport.is_following_tail());
    assert_eq!(viewport.scroll_offset_lines(), 3);
}

#[test]
fn scroll_to_bottom_reenables_follow_tail() {
    let mut viewport = TranscriptViewport::default();

    viewport.scroll_up(10);
    viewport.scroll_to_bottom();

    assert!(viewport.is_following_tail());
    assert_eq!(viewport.scroll_offset_lines(), 0);
}
