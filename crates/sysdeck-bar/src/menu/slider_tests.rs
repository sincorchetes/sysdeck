//! The menu of an indicator: the slider and what is read again.

use super::tests::{entry, menu};
use super::*;

/// ```text
/// 1 Level (a slider) / 2 Mute
/// ```
fn with_slider() -> Open {
    let root = Entry {
        children: vec![entry(1, "Level"), entry(2, "Mute")],
        ..entry(0, "")
    };
    Open::indicator(
        Indicator::Sound,
        root,
        Some(1),
        Pins::Names(vec!["speakers".to_owned()]),
    )
}

#[test]
fn left_and_right_move_the_slider_that_is_chosen_and_the_menu_stays() {
    let mut open = with_slider();
    open.key(Key::Down);
    assert_eq!(open.key(Key::Right), Outcome::Adjust(1, 1));
    assert_eq!(open.key(Key::Left), Outcome::Adjust(1, -1));
    assert_eq!(open.chosen(0), Some(0));
}

#[test]
fn left_and_right_do_nothing_special_on_the_other_entries_of_an_indicator() {
    let mut open = with_slider();
    open.key(Key::Down);
    open.key(Key::Down);
    assert_eq!(open.chosen(0), Some(1));
    assert_eq!(open.key(Key::Right), Outcome::Same);
    assert_eq!(open.key(Key::Left), Outcome::Same);
}

#[test]
fn a_slider_is_moved_and_not_pressed_but_the_other_entries_are() {
    let mut open = with_slider();
    assert_eq!(open.press(0, 0), Outcome::Same);
    assert_eq!(open.press(0, 1), Outcome::Click(2));
    open.key(Key::Down);
    assert_eq!(open.key(Key::Enter), Outcome::Same);
}

#[test]
fn a_menu_of_the_tray_has_no_slider_so_its_arrows_open_and_close_submenus() {
    let mut open = menu();
    assert_eq!(open.tray().map(|(_, path)| path), Some("/Menu"));
    open.key(Key::Up);
    assert_eq!(open.key(Key::Right), Outcome::Changed);
    assert_eq!(open.levels(), 2);
    assert_eq!(open.key(Key::Left), Outcome::Changed);
}

#[test]
fn an_indicator_menu_is_not_a_menu_of_the_tray_and_is_read_again_keeping_its_pins() {
    let mut open = with_slider();
    assert_eq!(open.tray(), None);
    assert_eq!(open.owner, Owner::Indicator(Indicator::Sound));
    assert_eq!(open.pins, Pins::Names(vec!["speakers".to_owned()]));
    open.key(Key::Down);
    let root = Entry {
        children: vec![entry(1, "Level"), entry(2, "Mute"), entry(100, "HDMI")],
        ..entry(0, "")
    };
    let both = Pins::Names(vec!["speakers".to_owned(), "hdmi".to_owned()]);
    open.refreshed(root, both.clone());
    assert_eq!(open.entries(0).len(), 3);
    assert_eq!(open.pins, both);
    assert_eq!(open.chosen(0), Some(0), "what was chosen stays chosen");
}

#[test]
fn the_slider_is_found_by_its_place_and_no_other_entry_is() {
    let open = with_slider();
    assert_eq!(open.slider_at(0, 0), Some(1));
    assert_eq!(open.slider_at(0, 1), None);
    assert_eq!(open.slider_at(0, 9), None, "past the entries");
    assert_eq!(open.slider_at(3, 0), None, "a panel that is not open");
    assert_eq!(menu().slider_at(0, 0), None, "a menu of the tray has none");
}
