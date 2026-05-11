use pi_tui::input::InputBuffer;

#[test]
fn inserts_plain_text_at_cursor() {
    let mut input = InputBuffer::new();

    input.insert("hello");
    input.move_left();
    input.insert("!");

    assert_eq!(input.text(), "hell!o");
    assert_eq!(input.cursor(), 5);
}

#[test]
fn deletes_backward_at_cursor() {
    let mut input = InputBuffer::from("hello");

    input.delete_backward();

    assert_eq!(input.text(), "hell");
    assert_eq!(input.cursor(), 4);
}

#[test]
fn moves_left_and_right_on_utf8_boundaries() {
    let mut input = InputBuffer::from("aé中");

    input.move_left();
    assert_eq!(input.cursor(), "aé".len());

    input.move_left();
    assert_eq!(input.cursor(), "a".len());

    input.move_right();
    assert_eq!(input.cursor(), "aé".len());
}

#[test]
fn moves_start_and_end() {
    let mut input = InputBuffer::from("hello");

    input.move_start();
    assert_eq!(input.cursor(), 0);

    input.move_end();
    assert_eq!(input.cursor(), 5);
}

#[test]
fn clears_input() {
    let mut input = InputBuffer::from("hello");

    input.clear();

    assert_eq!(input.text(), "");
    assert_eq!(input.cursor(), 0);
}

#[test]
fn inserts_newline() {
    let mut input = InputBuffer::from("hello");

    input.move_start();
    input.insert_newline();

    assert_eq!(input.text(), "\nhello");
    assert_eq!(input.cursor(), 1);
}
