use super::*;

fn open_with(text: Option<&str>) -> NixModal {
    let mut modal = NixModal::default();
    modal.open(text.map(str::to_owned), None);
    modal
}

#[test]
fn y_asks_to_copy_the_text_once_and_marks_it() {
    let mut modal = open_with(Some("a = 1;\n"));
    assert!(!modal.is_copied());
    modal.handle_key(KeyCode::Char('y'));
    assert!(modal.is_copied());
    assert!(modal.is_open(), "it stays open to be read");
    assert_eq!(modal.take_copy().as_deref(), Some("a = 1;\n"));
    assert_eq!(modal.take_copy(), None);
}

#[test]
fn with_nothing_to_show_there_is_nothing_to_copy() {
    let mut modal = open_with(None);
    modal.handle_key(KeyCode::Char('y'));
    assert_eq!(modal.take_copy(), None);
    assert!(!modal.is_copied());
}

#[test]
fn the_keys_that_go_back_close_it_and_the_others_do_not_close_it() {
    for key in [KeyCode::Esc, KeyCode::Left, KeyCode::Char('#')] {
        let mut modal = open_with(Some("x"));
        modal.handle_key(key);
        assert!(!modal.is_open(), "{key:?}");
    }
    let mut modal = open_with(Some("x"));
    modal.handle_key(KeyCode::Char('j'));
    assert!(modal.is_open());
}

#[test]
fn opening_again_forgets_the_copy() {
    let mut modal = open_with(Some("x"));
    modal.handle_key(KeyCode::Char('y'));
    modal.open(Some("y".into()), None);
    assert!(!modal.is_copied());
    assert_eq!(modal.take_copy(), None, "an old request is not kept");
    assert_eq!(modal.text(), Some("y"));
}
