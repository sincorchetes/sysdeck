use sysdeck_tray::Toggle;

use super::*;

fn entry(id: i32, label: &str) -> Entry {
    Entry {
        id,
        label: label.to_owned(),
        kind: Kind::Normal,
        enabled: true,
        toggle: None::<Toggle>,
        children: Vec::new(),
    }
}

fn separator() -> Entry {
    Entry {
        kind: Kind::Separator,
        ..entry(0, "")
    }
}

fn disabled(id: i32) -> Entry {
    Entry {
        enabled: false,
        ..entry(id, "off")
    }
}

/// ```text
/// 1 Open / separator / 3 off / 4 More > (5 Deep, 6 Deeper)
/// ```
fn menu() -> Open {
    let more = Entry {
        children: vec![entry(5, "Deep"), entry(6, "Deeper")],
        ..entry(4, "More")
    };
    let root = Entry {
        children: vec![entry(1, "Open"), separator(), disabled(3), more],
        ..entry(0, "")
    };
    Open::new(
        Address::registered("org.a.A", ":1.1").unwrap(),
        "/Menu".into(),
        root,
    )
}

#[test]
fn the_keys_move_over_what_can_be_chosen_and_go_round() {
    let mut open = menu();
    assert_eq!(open.chosen(0), None);
    assert_eq!(open.key(Key::Down), Outcome::Changed);
    assert_eq!(open.chosen(0), Some(0));
    // Neither the separator nor the entry that is off is chosen.
    open.key(Key::Down);
    assert_eq!(open.chosen(0), Some(3));
    open.key(Key::Down);
    assert_eq!(open.chosen(0), Some(0));
    open.key(Key::Up);
    assert_eq!(open.chosen(0), Some(3));
}

#[test]
fn up_from_nothing_goes_to_the_last_entry() {
    let mut open = menu();
    open.key(Key::Up);
    assert_eq!(open.chosen(0), Some(3));
}

#[test]
fn enter_chooses_an_entry_that_does_something_and_opens_a_submenu() {
    let mut open = menu();
    open.key(Key::Down);
    assert_eq!(open.key(Key::Enter), Outcome::Click(1));
    open.key(Key::Down);
    assert_eq!(open.key(Key::Enter), Outcome::Changed);
    assert_eq!(open.levels(), 2);
    assert_eq!(open.chosen(1), Some(0));
    assert_eq!(open.key(Key::Enter), Outcome::Click(5));
}

#[test]
fn right_opens_and_left_closes_a_submenu_and_escape_closes_all() {
    let mut open = menu();
    assert_eq!(open.key(Key::Right), Outcome::Same);
    open.key(Key::Up);
    assert_eq!(open.key(Key::Right), Outcome::Changed);
    assert_eq!(open.levels(), 2);
    assert_eq!(open.key(Key::Right), Outcome::Same);
    assert_eq!(open.key(Key::Left), Outcome::Changed);
    assert_eq!(open.levels(), 1);
    assert_eq!(open.key(Key::Left), Outcome::Same);
    assert_eq!(open.key(Key::Escape), Outcome::Close);
}

#[test]
fn the_pointer_over_an_entry_chooses_it_and_a_submenu_opens_by_itself() {
    let mut open = menu();
    assert_eq!(open.hover(0, 0), Outcome::Changed);
    assert_eq!(open.hover(0, 0), Outcome::Same);
    assert_eq!(open.hover(0, 3), Outcome::Changed);
    assert_eq!(open.levels(), 2);
    assert_eq!(open.hover(0, 3), Outcome::Same);
    assert_eq!(open.hover(1, 1), Outcome::Changed);
    // Back to a plain entry of the first panel closes it.
    assert_eq!(open.hover(0, 0), Outcome::Changed);
    assert_eq!(open.levels(), 1);
}

#[test]
fn what_cannot_be_chosen_is_not() {
    let mut open = menu();
    for index in [1, 2, 9] {
        assert_eq!(open.hover(0, index), Outcome::Same);
        assert_eq!(open.press(0, index), Outcome::Same);
    }
    assert_eq!(open.hover(7, 0), Outcome::Same);
    assert_eq!(open.chosen(0), None);
}

#[test]
fn pressing_an_entry_sends_it_and_pressing_a_submenu_opens_it() {
    let mut open = menu();
    assert_eq!(open.press(0, 0), Outcome::Click(1));
    assert_eq!(open.press(0, 3), Outcome::Changed);
    assert_eq!(open.entries(1).len(), 2);
    assert_eq!(open.press(1, 1), Outcome::Click(6));
}
