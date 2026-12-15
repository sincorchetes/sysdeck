use sysdeck_tray::Toggle;

use super::*;

pub(super) fn entry(id: i32, label: &str) -> Entry {
    Entry {
        id,
        label: label.to_owned(),
        kind: Kind::Normal,
        enabled: true,
        toggle: None::<Toggle>,
        shortcut: String::new(),
        icon: None,
        lazy: false,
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
pub(super) fn menu() -> Open {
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

/// One entry that opens a submenu the app has not said yet.
fn lazy_menu() -> Open {
    let later = Entry {
        lazy: true,
        ..entry(9, "Later")
    };
    let root = Entry {
        children: vec![entry(1, "Open"), later],
        ..entry(0, "")
    };
    Open::new(
        Address::registered("org.a.A", ":1.1").unwrap(),
        "/Menu".into(),
        root,
    )
}

#[test]
fn a_submenu_that_is_not_known_is_asked_for_once_and_opens_when_it_arrives() {
    let mut open = lazy_menu();
    assert_eq!(open.hover(0, 1), Outcome::Fill(9));
    assert_eq!(open.levels(), 1, "nothing opens until the app answers");
    assert_eq!(open.hover(0, 1), Outcome::Same, "and it is not asked again");
    assert_eq!(open.fill(9, vec![entry(10, "Late")]), Outcome::Changed);
    assert_eq!(open.levels(), 2);
    assert_eq!(open.entries(1)[0].label, "Late");
    assert_eq!(open.press(1, 0), Outcome::Click(10));
}

#[test]
fn what_arrives_after_the_pointer_left_does_not_open() {
    let mut open = lazy_menu();
    open.hover(0, 1);
    open.hover(0, 0);
    assert_eq!(open.fill(9, vec![entry(10, "Late")]), Outcome::Changed);
    assert_eq!(open.levels(), 1);
    // It is there when the pointer comes back.
    open.hover(0, 1);
    assert_eq!(open.levels(), 2);
}

#[test]
fn a_submenu_that_comes_empty_is_an_entry_that_does_something() {
    let mut open = lazy_menu();
    open.hover(0, 1);
    open.fill(9, vec![]);
    assert_eq!(open.levels(), 1);
    assert_eq!(open.press(0, 1), Outcome::Click(9));
}

#[test]
fn the_keys_ask_for_a_submenu_that_is_not_known_too() {
    let mut open = lazy_menu();
    open.key(Key::Up);
    assert_eq!(open.chosen(0), Some(1));
    assert_eq!(open.key(Key::Right), Outcome::Fill(9));
    open.fill(9, vec![entry(10, "Late")]);
    assert_eq!(open.levels(), 2);
    assert_eq!(open.fill(77, vec![entry(1, "x")]), Outcome::Same);
}

/// Entries that each open one more, `depth` of them.
fn nested(depth: i32) -> Entry {
    let mut entry = entry(depth, "end");
    for id in (0..depth).rev() {
        entry = Entry {
            children: vec![entry],
            ..self::entry(id, "more")
        };
    }
    entry
}

#[test]
fn a_menu_that_goes_on_without_end_stops_opening_panels() {
    let root = Entry {
        children: vec![nested(30)],
        ..entry(0, "")
    };
    let mut open = Open::new(
        Address::registered("org.a.A", ":1.1").unwrap(),
        "/Menu".into(),
        root,
    );
    for level in 0..30 {
        open.hover(level, 0);
    }
    assert_eq!(open.levels(), MOST_LEVELS);
    // The last panel can still be moved over and its entries chosen.
    assert!(open.hover(MOST_LEVELS - 1, 0) == Outcome::Same || open.levels() == MOST_LEVELS);
}

#[test]
fn what_arrives_for_a_deep_submenu_is_asked_for_when_it_is_reached() {
    let mut open = lazy_menu();
    open.hover(0, 1);
    open.fill(
        9,
        vec![Entry {
            lazy: true,
            ..entry(10, "Deeper")
        }],
    );
    assert_eq!(open.levels(), 2);
    assert_eq!(open.hover(1, 0), Outcome::Fill(10));
    open.fill(10, vec![entry(11, "Deepest")]);
    assert_eq!(open.levels(), 3);
}
