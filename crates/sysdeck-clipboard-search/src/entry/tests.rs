use super::*;

fn entry(id: u64, label: &str) -> Entry {
    Entry {
        id,
        label: label.into(),
    }
}

fn history() -> Vec<Entry> {
    vec![
        entry(3, "Hello World"),
        entry(2, "IMAGE 1920×1080"),
        entry(1, "hello again"),
    ]
}

#[test]
fn a_row_becomes_an_entry_with_a_label_that_is_bounded_and_has_no_control_characters() {
    let entry = Entry::of((7, "a\nb\x1b[31mc".into(), false));
    assert_eq!(entry.id, 7);
    assert_eq!(entry.label, "a b [31mc");
    let long = Entry::of((1, "x".repeat(MOST_LABEL + 50), false));
    assert_eq!(long.label.chars().count(), MOST_LABEL);
    assert_eq!(Entry::of((2, "IMAGE 1×1".into(), true)).label, "IMAGE 1×1");
}

#[test]
fn nothing_typed_finds_everything_in_the_order_of_the_history() {
    assert_eq!(find(&history(), ""), [0, 1, 2]);
    assert_eq!(find(&history(), "   "), [0, 1, 2]);
}

#[test]
fn the_case_does_not_matter() {
    assert_eq!(find(&history(), "HELLO"), [0, 2]);
    assert_eq!(find(&history(), "image"), [1]);
}

#[test]
fn every_word_must_be_in_the_label_in_any_order() {
    assert_eq!(find(&history(), "world hello"), [0]);
    assert_eq!(find(&history(), "hello zzz"), Vec::<usize>::new());
    assert_eq!(find(&history(), "1920×1080"), [1]);
}
