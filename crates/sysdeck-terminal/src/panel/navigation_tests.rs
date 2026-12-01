//! Moving between panes by direction, and closing the pane whose program ended.

use crossterm::event::KeyCode;
use sysdeck_panel::PanelView;

use super::tests::{command, opened, output_of, text};
use crate::pump::Kind;

/// An opened terminal with its focused pane to the right of another (`|`) or below it
/// (`-`), already drawn so that the panes have a place on the screen.
fn split(key: char) -> super::Terminal {
    let (mut terminal, _) = opened();
    command(&mut terminal, KeyCode::Char(key));
    text(&mut terminal, 40, 10);
    assert_eq!(terminal.workspace.focused_id(), Some(2));
    terminal
}

fn focused(terminal: &super::Terminal) -> u32 {
    terminal.workspace.focused_id().unwrap()
}

#[test]
fn h_and_l_and_the_arrows_move_between_panes_side_by_side() {
    let mut terminal = split('|');
    command(&mut terminal, KeyCode::Char('h'));
    assert_eq!(focused(&terminal), 1);
    command(&mut terminal, KeyCode::Char('l'));
    assert_eq!(focused(&terminal), 2);
    command(&mut terminal, KeyCode::Left);
    assert_eq!(focused(&terminal), 1);
    command(&mut terminal, KeyCode::Right);
    assert_eq!(focused(&terminal), 2);
    assert!(!terminal.take_focus_release());
}

#[test]
fn j_and_k_and_the_arrows_move_between_panes_one_above_the_other() {
    let mut terminal = split('-');
    command(&mut terminal, KeyCode::Char('k'));
    assert_eq!(focused(&terminal), 1);
    command(&mut terminal, KeyCode::Char('j'));
    assert_eq!(focused(&terminal), 2);
    command(&mut terminal, KeyCode::Up);
    assert_eq!(focused(&terminal), 1);
    command(&mut terminal, KeyCode::Down);
    assert_eq!(focused(&terminal), 2);
    assert!(!terminal.take_focus_release());
}

#[test]
fn with_no_pane_that_way_the_focus_stays_and_only_going_left_leaves() {
    let mut terminal = split('|');
    for key in ['l', 'j', 'k'] {
        command(&mut terminal, KeyCode::Char(key));
        assert_eq!(focused(&terminal), 2);
        assert!(!terminal.take_focus_release(), "{key}");
    }
    command(&mut terminal, KeyCode::Char('h'));
    command(&mut terminal, KeyCode::Char('h'));
    assert_eq!(focused(&terminal), 1);
    assert!(terminal.take_focus_release(), "left of the first pane");
}

#[test]
fn escape_always_leaves_even_with_panes_around() {
    let mut terminal = split('|');
    command(&mut terminal, KeyCode::Esc);
    assert!(terminal.take_focus_release());
    assert_eq!(focused(&terminal), 2);
}

#[test]
fn before_anything_is_drawn_there_is_no_neighbor() {
    let (mut terminal, _) = opened();
    command(&mut terminal, KeyCode::Char('|'));
    command(&mut terminal, KeyCode::Char('h'));
    assert_eq!(focused(&terminal), 2);
    assert!(terminal.take_focus_release());
}

#[test]
fn a_pane_whose_program_ended_closes_and_its_sibling_takes_the_focus() {
    let mut terminal = split('|');
    output_of(&mut terminal, 2, 1, Kind::Ended);
    assert_eq!(terminal.workspace.pane_count(), 1);
    assert_eq!(focused(&terminal), 1);
    assert!(!terminal.take_focus_release(), "there is still a pane");
    assert!(!text(&mut terminal, 40, 3).contains("ended"));
}

#[test]
fn a_pane_without_the_focus_that_ends_closes_and_the_focus_stays() {
    let mut terminal = split('|');
    output_of(&mut terminal, 1, 1, Kind::Ended);
    assert_eq!(terminal.workspace.pane_count(), 1);
    assert_eq!(focused(&terminal), 2);
}

#[test]
fn an_end_from_an_old_run_closes_nothing() {
    let mut terminal = split('|');
    output_of(&mut terminal, 2, 99, Kind::Ended);
    assert_eq!(terminal.workspace.pane_count(), 2);
}

#[test]
fn the_last_pane_stays_to_say_so_and_asks_to_give_the_focus_back_once() {
    let (mut terminal, _) = opened();
    output_of(&mut terminal, 1, 1, Kind::Ended);
    assert_eq!(terminal.workspace.pane_count(), 1);
    assert!(text(&mut terminal, 60, 2).contains("ended"));
    assert!(terminal.take_focus_release());
    assert!(!terminal.take_focus_release());
}

#[test]
fn the_end_of_a_program_in_another_tab_closes_it_and_keeps_the_active_tab() {
    let (mut terminal, _) = opened();
    command(&mut terminal, KeyCode::Char('c'));
    command(&mut terminal, KeyCode::Char('c'));
    assert_eq!(terminal.workspace.active_tab(), 2);
    output_of(&mut terminal, 1, 1, Kind::Ended);
    assert_eq!(terminal.workspace.tab_count(), 2);
    assert_eq!(terminal.workspace.active_tab(), 1, "still the same tab");
    assert_eq!(focused(&terminal), 3);
    command(&mut terminal, KeyCode::Char('p'));
    output_of(&mut terminal, 3, 1, Kind::Ended);
    assert_eq!(terminal.workspace.tab_count(), 1);
    assert_eq!(terminal.workspace.active_tab(), 0);
    assert_eq!(focused(&terminal), 2);
    assert!(!terminal.take_focus_release(), "a pane is left");
}

/// Four tabs (panes 1 to 4) with the second one active, so the active index is neither
/// the first nor the last.
fn four_tabs_on_the_second() -> super::Terminal {
    let (mut terminal, _) = opened();
    for _ in 0..3 {
        command(&mut terminal, KeyCode::Char('c'));
    }
    command(&mut terminal, KeyCode::Char('p'));
    command(&mut terminal, KeyCode::Char('p'));
    assert_eq!(
        (terminal.workspace.active_tab(), focused(&terminal)),
        (1, 2)
    );
    terminal
}

#[test]
fn a_tab_before_the_active_one_closes_and_the_same_tab_stays_active() {
    let mut terminal = four_tabs_on_the_second();
    output_of(&mut terminal, 1, 1, Kind::Ended);
    assert_eq!(terminal.workspace.tab_count(), 3);
    assert_eq!(terminal.workspace.active_tab(), 0);
    assert_eq!(focused(&terminal), 2, "the tab that was active");
}

#[test]
fn the_active_tab_closes_and_the_next_one_takes_its_place() {
    let mut terminal = four_tabs_on_the_second();
    output_of(&mut terminal, 2, 1, Kind::Ended);
    assert_eq!(terminal.workspace.tab_count(), 3);
    assert_eq!(terminal.workspace.active_tab(), 1);
    assert_eq!(focused(&terminal), 3);
}

#[test]
fn a_tab_after_the_active_one_closes_without_moving_it() {
    let (mut terminal, _) = opened();
    command(&mut terminal, KeyCode::Char('c'));
    command(&mut terminal, KeyCode::Char('c'));
    command(&mut terminal, KeyCode::Char('n'));
    assert_eq!(terminal.workspace.active_tab(), 0);
    output_of(&mut terminal, 3, 1, Kind::Ended);
    assert_eq!(terminal.workspace.tab_count(), 2);
    assert_eq!(terminal.workspace.active_tab(), 0);
    assert_eq!(focused(&terminal), 1);
}
