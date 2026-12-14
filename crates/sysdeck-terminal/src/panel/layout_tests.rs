//! Tabs and panes, driven through the keys the user types.

use crossterm::event::KeyCode;

use ratatui::{Terminal as Backend, backend::TestBackend, buffer::Buffer};
use sysdeck_panel::{PanelView, palette};

use super::tests::{command, opened, output_of, press, text};
use crate::{
    pump::Kind,
    workspace::{MAX_PANES, MAX_TABS},
};
use crossterm::event::KeyModifiers;

fn type_key(terminal: &mut super::Terminal, c: char) {
    press(terminal, KeyCode::Char(c), KeyModifiers::NONE);
}

#[test]
fn a_new_tab_starts_its_own_program_and_the_keys_go_to_it() {
    let (mut terminal, record) = opened();
    assert_eq!(command(&mut terminal, KeyCode::Char('c')), 1);
    assert_eq!(record.lock().unwrap().spawns.len(), 2);
    type_key(&mut terminal, 'x');
    assert_eq!(record.lock().unwrap().written, b"x");
}

#[test]
fn with_more_than_one_tab_the_first_row_names_them() {
    let (mut terminal, _) = opened();
    assert!(!text(&mut terminal, 20, 3).contains(" 1 "));
    command(&mut terminal, KeyCode::Char('c'));
    assert!(text(&mut terminal, 20, 3).starts_with(" 1  2 "));
}

#[test]
fn a_new_tab_and_a_split_open_in_the_folder_of_the_focused_pane() {
    let (mut terminal, record) = opened();
    record.lock().unwrap().folder = Some("/work/src".into());
    command(&mut terminal, KeyCode::Char('c'));
    command(&mut terminal, KeyCode::Char('-'));
    let started = record.lock().unwrap().started_in.clone();
    // The first one has no pane beside it to take the folder from.
    assert_eq!(started[0], None);
    assert_eq!(
        started[1].as_deref(),
        Some(std::path::Path::new("/work/src"))
    );
    assert_eq!(
        started[2].as_deref(),
        Some(std::path::Path::new("/work/src"))
    );
}

#[test]
fn a_program_that_does_not_say_its_folder_starts_the_next_one_in_the_default() {
    let (mut terminal, record) = opened();
    command(&mut terminal, KeyCode::Char('c'));
    assert_eq!(record.lock().unwrap().started_in, [None, None]);
}

#[test]
fn the_tabs_are_named_by_what_runs_in_them() {
    let (mut terminal, record) = opened();
    record.lock().unwrap().title = Some("vim".into());
    command(&mut terminal, KeyCode::Char('c'));
    assert!(text(&mut terminal, 30, 3).starts_with(" 1 vim  2 vim "));
}

#[test]
fn tabs_cycle_forward_and_back() {
    let (mut terminal, _) = opened();
    command(&mut terminal, KeyCode::Char('c'));
    command(&mut terminal, KeyCode::Char('c'));
    assert_eq!(terminal.workspace.active_tab(), 2);
    command(&mut terminal, KeyCode::Char('n'));
    assert_eq!(terminal.workspace.active_tab(), 0);
    command(&mut terminal, KeyCode::Char('p'));
    assert_eq!(terminal.workspace.active_tab(), 2);
}

#[test]
fn splitting_starts_a_program_in_the_new_pane_and_it_gets_the_focus() {
    let (mut terminal, record) = opened();
    assert_eq!(command(&mut terminal, KeyCode::Char('|')), 1);
    assert_eq!(terminal.workspace.pane_count(), 2);
    type_key(&mut terminal, 'x');
    assert_eq!(record.lock().unwrap().written, b"x");
}

#[test]
fn each_pane_is_drawn_in_its_own_area_and_resized_to_it() {
    let (mut terminal, record) = opened();
    command(&mut terminal, KeyCode::Char('|'));
    output_of(&mut terminal, 1, 1, Kind::Output(b"left".to_vec()));
    output_of(&mut terminal, 2, 1, Kind::Output(b"right".to_vec()));
    let screen = text(&mut terminal, 40, 6);
    assert!(
        screen.contains("left") && screen.contains("right"),
        "{screen}"
    );
    // 40 columns split in two, minus the border of each: 18 columns, 4 rows.
    assert!(
        record
            .lock()
            .unwrap()
            .resizes
            .iter()
            .any(|s| s.cols == 18 && s.rows == 4)
    );
}

#[test]
fn o_moves_the_focus_to_the_next_pane() {
    let (mut terminal, record) = opened();
    command(&mut terminal, KeyCode::Char('-'));
    command(&mut terminal, KeyCode::Char('o'));
    type_key(&mut terminal, 'y');
    assert_eq!(record.lock().unwrap().written, b"y");
    command(&mut terminal, KeyCode::Char('o'));
    type_key(&mut terminal, 'z');
    assert_eq!(record.lock().unwrap().written, b"yz");
}

#[test]
fn closing_a_pane_ends_its_program_and_the_sibling_takes_the_space() {
    let (mut terminal, record) = opened();
    command(&mut terminal, KeyCode::Char('|'));
    command(&mut terminal, KeyCode::Char('x'));
    assert_eq!(terminal.workspace.pane_count(), 1);
    assert_eq!(record.lock().unwrap().dropped, 1);
}

#[test]
fn closing_the_last_pane_of_a_tab_closes_the_tab_but_never_the_last_one() {
    let (mut terminal, _) = opened();
    command(&mut terminal, KeyCode::Char('c'));
    command(&mut terminal, KeyCode::Char('x'));
    assert_eq!(terminal.workspace.tab_count(), 1);
    command(&mut terminal, KeyCode::Char('x'));
    assert_eq!(terminal.workspace.tab_count(), 1);
    assert_eq!(terminal.workspace.pane_count(), 1);
}

#[test]
fn messages_for_a_closed_pane_are_ignored() {
    let (mut terminal, _) = opened();
    command(&mut terminal, KeyCode::Char('|'));
    command(&mut terminal, KeyCode::Char('x'));
    output_of(&mut terminal, 2, 1, Kind::Output(b"ghost".to_vec()));
    assert!(!text(&mut terminal, 20, 3).contains("ghost"));
}

#[test]
fn tabs_and_panes_are_capped() {
    let (mut terminal, record) = opened();
    for _ in 0..MAX_TABS * 2 {
        command(&mut terminal, KeyCode::Char('c'));
    }
    assert_eq!(terminal.workspace.tab_count(), MAX_TABS);
    for _ in 0..MAX_PANES * 2 {
        command(&mut terminal, KeyCode::Char('|'));
    }
    assert_eq!(terminal.workspace.pane_count(), MAX_PANES);
    assert_eq!(record.lock().unwrap().spawns.len(), MAX_PANES);
}

fn buffer(terminal: &mut super::Terminal, width: u16, height: u16) -> Buffer {
    let mut backend = Backend::new(TestBackend::new(width, height)).unwrap();
    backend.draw(|f| terminal.draw(f, f.area())).unwrap();
    backend.backend().buffer().clone()
}

#[test]
fn a_minus_splits_into_rows_and_the_new_pane_has_the_focus() {
    let (mut terminal, _) = opened();
    assert_eq!(command(&mut terminal, KeyCode::Char('-')), 1);
    assert_eq!(terminal.workspace.pane_count(), 2);
    assert_eq!(terminal.workspace.focused_id(), Some(2));
}

#[test]
fn o_visits_every_pane_in_turn_and_comes_back() {
    let (mut terminal, _) = opened();
    command(&mut terminal, KeyCode::Char('-'));
    command(&mut terminal, KeyCode::Char('-'));
    let mut visited = Vec::new();
    for _ in 0..4 {
        command(&mut terminal, KeyCode::Char('o'));
        visited.push(terminal.workspace.focused_id().unwrap());
    }
    assert_ne!(visited[0], visited[1]);
    assert_ne!(visited[1], visited[2]);
    assert_ne!(visited[0], visited[2]);
    assert_eq!(visited[0], visited[3]);
}

#[test]
fn closing_the_last_tab_pane_leaves_a_valid_active_tab() {
    let (mut terminal, _) = opened();
    command(&mut terminal, KeyCode::Char('c'));
    command(&mut terminal, KeyCode::Char('x'));
    assert_eq!(terminal.workspace.active_tab(), 0);
    text(&mut terminal, 20, 3);
}

#[test]
fn a_live_program_is_not_restarted() {
    let (mut terminal, record) = opened();
    assert!(terminal.workspace.restart_focused().is_empty());
    assert_eq!(record.lock().unwrap().spawns.len(), 1);
}

#[test]
fn the_focused_pane_has_the_accent_border_and_the_others_the_muted_one() {
    let (mut terminal, _) = opened();
    command(&mut terminal, KeyCode::Char('|'));
    let screen = buffer(&mut terminal, 40, 6);
    assert_eq!(screen[(0, 0)].fg, palette::muted());
    assert_eq!(screen[(20, 0)].fg, palette::accent());
}

#[test]
fn the_tab_bar_marks_the_active_tab() {
    let (mut terminal, _) = opened();
    command(&mut terminal, KeyCode::Char('c'));
    let screen = buffer(&mut terminal, 20, 3);
    assert_eq!(screen[(4, 0)].bg, palette::surface());
    assert_ne!(screen[(1, 0)].bg, palette::surface());
}

#[test]
fn the_tab_bar_takes_the_first_row_and_the_pane_gets_the_rest() {
    let (mut terminal, record) = opened();
    command(&mut terminal, KeyCode::Char('c'));
    output_of(&mut terminal, 2, 1, Kind::Output(b"second".to_vec()));
    let screen = text(&mut terminal, 20, 3);
    let rows: Vec<&str> = screen.lines().collect();
    assert!(rows[0].starts_with(" 1  2 "), "{screen}");
    assert!(rows[1].starts_with("second"), "{screen}");
    assert!(
        record
            .lock()
            .unwrap()
            .resizes
            .iter()
            .any(|s| s.rows == 2 && s.cols == 20)
    );
}

#[test]
fn the_tab_bar_needs_two_rows_to_fit() {
    let (mut terminal, _) = opened();
    command(&mut terminal, KeyCode::Char('c'));
    assert!(text(&mut terminal, 20, 2).starts_with(" 1  2 "));
    assert!(!text(&mut terminal, 20, 1).contains(" 1  2 "));
}

#[test]
fn an_unknown_command_after_the_leader_does_nothing() {
    let (mut terminal, _) = opened();
    assert_eq!(command(&mut terminal, KeyCode::Char('z')), 0);
    assert_eq!(terminal.workspace.pane_count(), 1);
}
