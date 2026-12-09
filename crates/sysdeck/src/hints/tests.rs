use super::*;

fn hints(labels: &[&str]) -> Vec<Hint> {
    labels
        .iter()
        .map(|label| Hint {
            label: (*label).to_owned(),
            key: None,
        })
        .collect()
}

#[test]
fn a_help_line_is_read_as_one_hint_for_each_key() {
    let read = parse(" ?: help · j/k: select · Enter: open · x: delete");

    let labels: Vec<&str> = read.iter().map(|h| h.label.as_str()).collect();
    assert_eq!(
        labels,
        ["?: help", "j/k: select", "Enter: open", "x: delete"]
    );
}

#[test]
fn only_what_is_one_key_press_can_be_clicked() {
    let read =
        parse("?: help · j/k: select · Enter/l: open · Ctrl+B m: terminal · x: delete · Esc: back");

    let keys: Vec<Option<KeyCode>> = read.iter().map(|h| h.key).collect();
    assert_eq!(
        keys,
        [
            Some(KeyCode::Char('?')),
            None,
            Some(KeyCode::Enter),
            None,
            Some(KeyCode::Char('x')),
            Some(KeyCode::Esc),
        ]
    );
}

#[test]
fn text_with_no_key_is_kept_and_not_clickable() {
    let read = parse("nothing to do here");

    assert_eq!(read.len(), 1);
    assert_eq!(read[0].key, None);
    assert_eq!(read[0].split(), ("", "nothing to do here"));
}

#[test]
fn a_hint_splits_into_its_key_and_its_words() {
    let read = parse("x: delete");

    assert_eq!(read[0].split(), ("x", ": delete"));
}

#[test]
fn named_keys_are_told() {
    assert_eq!(key_of("Space"), Some(KeyCode::Char(' ')));
    assert_eq!(key_of("Tab"), Some(KeyCode::Tab));
    assert_eq!(key_of("Backspace"), Some(KeyCode::Backspace));
    assert_eq!(key_of("PgUp"), None);
    assert_eq!(key_of(""), None);
}

#[test]
fn hints_that_fit_stay_on_one_row() {
    let hints = hints(&["a: one", "b: two"]);

    let (rows, more) = flow(&hints, 40, 3);

    assert_eq!(rows, [vec![(0, 1), (1, 10)]]);
    assert!(!more);
}

#[test]
fn hints_that_do_not_fit_go_on_the_next_row() {
    let hints = hints(&["a: one", "b: two", "c: three"]);

    let (rows, more) = flow(&hints, 20, 3);

    assert_eq!(rows, [vec![(0, 1), (1, 10)], vec![(2, 1)]]);
    assert!(!more);
}

#[test]
fn what_does_not_fit_in_the_rows_given_is_told() {
    let hints = hints(&["aaaaaaaaaa", "bbbbbbbbbb", "cccccccccc", "dddddddddd"]);

    let (rows, more) = flow(&hints, 14, 2);

    assert_eq!(rows.len(), 2);
    assert!(more);
    assert!(rows.iter().flatten().all(|(index, _)| *index < 3));
}

#[test]
fn the_last_row_keeps_room_for_the_sign_that_there_is_more() {
    let hints = hints(&["aaaa", "bbbb", "cccc"]);

    let (rows, more) = flow(&hints, 12, 1);

    assert!(more);
    for (index, x) in rows.iter().flatten() {
        assert!(x + hints[*index].width() <= 12 - 2, "{rows:?}");
    }
}

#[test]
fn the_last_hint_may_use_the_whole_row() {
    let hints = hints(&["aaaa", "bbbbbbbb"]);

    let (rows, more) = flow(&hints, 18, 1);

    assert_eq!(rows, [vec![(0, 1), (1, 8)]]);
    assert!(!more);
}

#[test]
fn a_hint_wider_than_the_screen_is_still_placed() {
    let hints = hints(&["a very long hint that nobody can fit"]);

    let (rows, more) = flow(&hints, 10, 2);

    assert_eq!(rows, [vec![(0, 1)]]);
    assert!(!more);
}

#[test]
fn nothing_to_say_is_one_empty_row() {
    let (rows, more) = flow(&[], 40, 3);

    assert_eq!(rows, [Vec::<Placed>::new()]);
    assert!(!more);
}

#[test]
fn a_click_finds_the_hint_under_it() {
    let hits = Hits {
        hints: vec![(Rect::new(2, 9, 6, 1), KeyCode::Char('x'))],
        ..Hits::default()
    };

    assert_eq!(hits.hint_at(2, 9), Some(KeyCode::Char('x')));
    assert_eq!(hits.hint_at(7, 9), Some(KeyCode::Char('x')));
    assert_eq!(hits.hint_at(8, 9), None, "just past its end");
    assert_eq!(hits.hint_at(2, 8), None, "another row");
}

#[test]
fn a_click_finds_the_module_under_it_counting_what_is_scrolled_away() {
    let hits = Hits {
        sidebar: Rect::new(0, 0, 21, 10),
        sidebar_offset: 4,
        ..Hits::default()
    };

    assert_eq!(hits.module_at(3, 1), Some(4), "the first visible row");
    assert_eq!(hits.module_at(3, 3), Some(6));
    assert_eq!(hits.module_at(3, 0), None, "the border");
    assert_eq!(hits.module_at(3, 9), None, "the border below");
    assert_eq!(hits.module_at(0, 3), None, "the border at the side");
    assert_eq!(hits.module_at(25, 3), None, "outside the list");
}

#[test]
fn the_work_area_is_told_from_the_rest() {
    let hits = Hits {
        work: Rect::new(21, 0, 30, 10),
        ..Hits::default()
    };

    assert!(hits.in_work(21, 0));
    assert!(!hits.in_work(20, 0));
    assert!(!hits.in_work(51, 0));
}
