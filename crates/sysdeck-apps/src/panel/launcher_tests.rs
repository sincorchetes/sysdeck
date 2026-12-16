use std::sync::Arc;

use crossterm::event::{KeyEvent, KeyModifiers, MouseEvent};
use ratatui::{Terminal, backend::TestBackend};
use sysdeck_core::favorite_app::FavoriteApp;
use sysdeck_panel::{Focus, PanelView};

use super::*;
use crate::{
    job::tests_support::Fake,
    model::{DesktopApp, RunningUnit, Snapshot},
};

fn app(id: &str, name: &str, summary: &str) -> DesktopApp {
    DesktopApp {
        desktop_id: format!("{id}.desktop"),
        name: name.into(),
        summary: summary.into(),
        program: id.into(),
        args: vec![],
        terminal: false,
        categories: String::new(),
    }
}

fn snapshot() -> Snapshot {
    Snapshot {
        running: vec![RunningUnit {
            unit: "app-sysdeck-old-1.service".into(),
            description: "Old".into(),
            active_state: "active".into(),
            sub_state: "running".into(),
        }],
        custom_favorites: vec![FavoriteApp {
            name: "Notes".into(),
            program: "notes".into(),
            args: vec![],
            terminal: false,
        }],
        pinned_ids: vec!["firefox.desktop".into()],
        app_gpu: Default::default(),
        catalog: vec![
            app("firefox", "Firefox", "Web browser"),
            app("gimp", "GIMP", "Image editor"),
            app("inkscape", "Inkscape", "Vector graphics"),
        ],
    }
}

fn launcher() -> AppsPanel {
    let mut p = AppsPanel::with(Arc::new(Fake::default()));
    p.apply(Box::new(Message::Snapshot(Ok(snapshot()))));
    p.show_compact();
    p
}

fn press(p: &mut AppsPanel, code: KeyCode) {
    p.handle_key(code, Focus::Work);
}

fn type_in(p: &mut AppsPanel, text: &str) {
    text.chars().for_each(|c| press(p, KeyCode::Char(c)));
}

fn ctrl(p: &mut AppsPanel, c: char) {
    p.handle_key_event(
        KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL),
        Focus::Work,
    );
}

fn names(p: &AppsPanel) -> Vec<String> {
    p.rows()
        .iter()
        .map(|row| match row {
            Row::CustomFav(f) => f.name.clone(),
            Row::PinnedFav(a) | Row::Catalog(a) => a.name.clone(),
            Row::Running(u) => u.unit.clone(),
        })
        .collect()
}

fn sent(p: &mut AppsPanel) -> Vec<Request> {
    std::iter::from_fn(|| p.waiting.as_mut()?.try_recv().ok()).collect()
}

fn screen(p: &mut AppsPanel, width: u16, height: u16) -> String {
    let mut term = Terminal::new(TestBackend::new(width, height)).unwrap();
    term.draw(|f| p.draw(f, f.area())).unwrap();
    term.backend().to_string()
}

fn click(p: &mut AppsPanel, column: u16, row: u16) {
    p.handle_mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column,
        row,
        modifiers: KeyModifiers::NONE,
    });
}

#[test]
fn the_launcher_takes_every_key_as_text() {
    let mut p = launcher();

    assert!(p.captures_text());
    type_in(&mut p, "q?#bj");

    assert_eq!(p.filter, "q?#bj");
}

#[test]
fn it_lists_the_favorites_first_then_the_rest_without_repeating_them_or_the_running_units() {
    let p = launcher();

    assert_eq!(names(&p), ["Notes", "Firefox", "GIMP", "Inkscape"]);
}

#[test]
fn what_is_typed_narrows_the_results_and_puts_the_cursor_on_the_first() {
    let mut p = launcher();
    press(&mut p, KeyCode::Down);
    press(&mut p, KeyCode::Down);

    type_in(&mut p, "ink");

    assert_eq!(names(&p), ["Inkscape"]);
    assert_eq!(p.cursor(), 0);
}

#[test]
fn backspace_widens_the_search_again() {
    let mut p = launcher();
    type_in(&mut p, "ink");

    press(&mut p, KeyCode::Backspace);
    press(&mut p, KeyCode::Backspace);
    press(&mut p, KeyCode::Backspace);

    assert_eq!(p.filter, "");
    assert_eq!(names(&p).len(), 4);
}

#[test]
fn the_search_has_a_limit() {
    let mut p = launcher();

    type_in(&mut p, &"a".repeat(200));

    assert_eq!(p.filter.chars().count(), 64);
}

#[test]
fn control_characters_are_not_typed() {
    let mut p = launcher();

    press(&mut p, KeyCode::Char('\u{1b}'));

    assert_eq!(p.filter, "");
}

#[test]
fn the_arrows_and_the_control_chords_move_the_cursor() {
    let mut p = launcher();

    press(&mut p, KeyCode::Down);
    assert_eq!(p.cursor(), 1);
    ctrl(&mut p, 'n');
    assert_eq!(p.cursor(), 2);
    ctrl(&mut p, 'p');
    press(&mut p, KeyCode::Up);
    assert_eq!(p.cursor(), 0);
    press(&mut p, KeyCode::End);
    assert_eq!(p.cursor(), 3);
    press(&mut p, KeyCode::Home);
    assert_eq!(p.cursor(), 0);
}

#[test]
fn control_u_empties_the_search() {
    let mut p = launcher();
    type_in(&mut p, "gimp");

    ctrl(&mut p, 'u');

    assert_eq!(p.filter, "");
}

#[test]
fn a_chord_that_is_not_one_of_those_types_nothing() {
    let mut p = launcher();

    ctrl(&mut p, 'x');

    assert_eq!(p.filter, "");
}

#[test]
fn enter_starts_the_one_under_the_cursor() {
    let mut p = launcher();
    type_in(&mut p, "gimp");

    press(&mut p, KeyCode::Enter);

    assert!(matches!(
        sent(&mut p).as_slice(),
        [Request::Act(Action::LaunchTransient { name, .. })] if name == "GIMP"
    ));
}

#[test]
fn esc_asks_to_close_the_launcher_once() {
    let mut p = launcher();

    press(&mut p, KeyCode::Esc);

    assert!(p.take_focus_release());
    assert!(!p.take_focus_release());
}

mod screen;
