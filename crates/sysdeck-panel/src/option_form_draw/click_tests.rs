//! What a click on the box of a form stands for.

use ratatui::{Terminal, backend::TestBackend};

use super::*;
use crate::{click::Region, option_form::OptionRow};

fn digits(c: char) -> bool {
    c.is_ascii_digit()
}

fn form() -> OptionForm {
    OptionForm::new(
        "Settings of lan",
        vec![
            OptionRow::toggle("Automatic", true),
            OptionRow::choice("Mode", vec!["fast".into(), "slow".into()], 1),
            OptionRow::text("Size", "", digits, 4, "default"),
            OptionRow::fixed("Name", "lan"),
        ],
    )
}

fn drawn(form: &OptionForm, height: u16) -> Vec<Region> {
    let mut terminal = Terminal::new(TestBackend::new(100, height)).unwrap();
    click::clear();
    terminal.draw(|f| draw(form, f, f.area())).unwrap();
    click::take()
}

/// What a click on the line `y` of the screen stands for, if the form said anything there.
fn at(regions: &[Region], y: u16) -> Option<&[KeyCode]> {
    click::topmost(regions, 40, y).map(|r| r.keys.as_slice())
}

#[test]
fn a_click_on_the_row_under_the_cursor_changes_it_when_it_is_a_switch_or_a_choice() {
    let regions = drawn(&form(), 12);

    // The box is centered in 12 lines: its border on line 2, the first row on line 3.
    assert_eq!(at(&regions, 3), Some([KeyCode::Right].as_slice()));
}

#[test]
fn a_click_on_another_row_moves_the_cursor_there_and_changes_a_switch() {
    let regions = drawn(&form(), 12);

    assert_eq!(
        at(&regions, 4),
        Some([KeyCode::Down, KeyCode::Right].as_slice()),
        "the choice, one row down"
    );
}

#[test]
fn a_click_on_a_text_row_only_moves_the_cursor_to_it() {
    let regions = drawn(&form(), 12);

    assert_eq!(
        at(&regions, 5),
        Some([KeyCode::Down, KeyCode::Down].as_slice())
    );
}

#[test]
fn the_rows_above_the_cursor_are_reached_going_up() {
    let mut form = form();
    form.focus = 3;

    let regions = drawn(&form, 12);

    assert_eq!(
        at(&regions, 3),
        Some([KeyCode::Up, KeyCode::Up, KeyCode::Up, KeyCode::Right].as_slice())
    );
}

#[test]
fn the_row_under_the_cursor_that_is_text_has_nothing_to_click() {
    let mut form = form();
    form.focus = 2;

    let regions = drawn(&form, 12);

    assert_eq!(at(&regions, 5), None);
}

#[test]
fn the_keys_at_the_bottom_can_be_clicked() {
    let regions = drawn(&form(), 12);

    let keys: Vec<Vec<KeyCode>> = regions.iter().map(|r| r.keys.clone()).collect();
    assert!(keys.contains(&vec![KeyCode::Enter]), "{keys:?}");
    assert!(keys.contains(&vec![KeyCode::Esc]), "{keys:?}");
}

#[test]
fn a_question_can_be_answered_with_a_click() {
    let mut form = form();
    form.ask("Save it?");

    let regions = drawn(&form, 12);

    let keys: Vec<Vec<KeyCode>> = regions.iter().map(|r| r.keys.clone()).collect();
    assert!(keys.contains(&vec![KeyCode::Char('y')]), "{keys:?}");
    assert!(keys.contains(&vec![KeyCode::Char('n')]), "{keys:?}");
    assert!(
        !keys.contains(&vec![KeyCode::Enter]),
        "the keys of the rows are not offered"
    );
}

#[test]
fn a_refusal_is_shown_and_not_clickable_as_keys() {
    let mut form = form();
    form.refuse(2, "Too big");

    let regions = drawn(&form, 12);

    assert!(
        regions.iter().all(|r| r.keys != [KeyCode::Enter]),
        "{regions:?}"
    );
}

#[test]
fn a_box_too_small_for_the_keys_does_not_panic() {
    let regions = drawn(&form(), 3);

    assert!(regions.len() <= 4);
}
