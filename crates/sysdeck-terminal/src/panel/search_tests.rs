//! Searching the history, driven through the keys the user types.

use crossterm::event::{KeyCode, KeyModifiers};

use super::tests::{command, opened, output, press, text};
use crate::pump::Kind;

fn type_text(terminal: &mut super::Terminal, text: &str) {
    for c in text.chars() {
        press(terminal, KeyCode::Char(c), KeyModifiers::NONE);
    }
}

/// A history with a word far above the screen.
fn with_history() -> (super::Terminal, super::tests::Shared) {
    let (mut terminal, record) = opened();
    let mut lines = String::from("needle here\r\n");
    for n in 0..30 {
        lines.push_str(&format!("filler {n}\r\n"));
    }
    output(&mut terminal, 1, Kind::Output(lines.into_bytes()));
    (terminal, record)
}

#[test]
fn the_slash_asks_for_what_to_look_for_and_shows_it_on_the_last_row_with_the_count() {
    let (mut terminal, _) = with_history();
    command(&mut terminal, KeyCode::Char('/'));
    type_text(&mut terminal, "needle");
    let rows: Vec<String> = text(&mut terminal, 40, 6)
        .lines()
        .map(String::from)
        .collect();
    assert!(rows[5].starts_with("/needle"), "{rows:?}");
    assert!(rows[5].trim_end().ends_with("1/1"), "{rows:?}");
}

#[test]
fn the_match_is_scrolled_into_view() {
    let (mut terminal, _) = with_history();
    assert!(!text(&mut terminal, 40, 6).contains("needle here"));
    command(&mut terminal, KeyCode::Char('/'));
    type_text(&mut terminal, "needle");
    assert!(text(&mut terminal, 40, 6).contains("needle here"));
}

#[test]
fn while_searching_the_keys_are_not_the_programs() {
    let (mut terminal, record) = with_history();
    command(&mut terminal, KeyCode::Char('/'));
    type_text(&mut terminal, "ab");
    press(&mut terminal, KeyCode::Backspace, KeyModifiers::NONE);
    press(&mut terminal, KeyCode::Enter, KeyModifiers::NONE);
    assert!(record.lock().unwrap().written.is_empty());
}

#[test]
fn escape_ends_the_search_and_the_keys_go_to_the_program_again() {
    let (mut terminal, record) = with_history();
    command(&mut terminal, KeyCode::Char('/'));
    type_text(&mut terminal, "needle");
    press(&mut terminal, KeyCode::Esc, KeyModifiers::NONE);
    assert!(!text(&mut terminal, 40, 6).contains("/needle"));
    press(&mut terminal, KeyCode::Char('x'), KeyModifiers::NONE);
    assert_eq!(record.lock().unwrap().written, b"x");
}

#[test]
fn a_query_with_no_match_says_so() {
    let (mut terminal, _) = with_history();
    command(&mut terminal, KeyCode::Char('/'));
    type_text(&mut terminal, "zzz");
    assert!(text(&mut terminal, 40, 6).contains("no matches"));
}

#[test]
fn a_program_that_ended_is_not_searched() {
    let (mut terminal, _) = opened();
    output(&mut terminal, 1, Kind::Ended);
    command(&mut terminal, KeyCode::Char('/'));
    type_text(&mut terminal, "x");
    assert!(!text(&mut terminal, 40, 6).contains("/x"));
}
