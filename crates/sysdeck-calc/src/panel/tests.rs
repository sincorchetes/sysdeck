use crossterm::event::{KeyCode, KeyEventKind, KeyEventState, KeyModifiers};
use ratatui::{Terminal, backend::TestBackend};

use super::*;

fn press(panel: &mut CalcPanel, code: KeyCode, modifiers: KeyModifiers, focus: Focus) {
    let key = KeyEvent {
        code,
        modifiers,
        kind: KeyEventKind::Press,
        state: KeyEventState::NONE,
    };
    assert!(panel.handle_key_event(key, focus).is_empty());
}

fn type_in(panel: &mut CalcPanel, text: &str) {
    for c in text.chars() {
        press(panel, KeyCode::Char(c), KeyModifiers::NONE, Focus::Work);
    }
}

fn panel() -> CalcPanel {
    CalcPanel::new(DecimalMark::Dot)
}

#[test]
fn the_panel_is_named_and_takes_the_keyboard() {
    let panel = panel();
    assert_eq!(panel.id(), "calc");
    assert_eq!(panel.icon(), "\u{f1ec}");
    assert!(panel.captures_text());
    assert!(!panel.takes_paste());
    assert!(!panel.wants_mouse());
    assert_eq!(panel.title(), rust_i18n::t!("title", locale = "en-US"));
    assert_eq!(panel.title(), "Calculator");
    assert!(panel.help().contains("Enter"));
}

#[test]
fn it_lists_its_keys_for_the_help() {
    let groups = panel().shortcuts();
    assert_eq!(groups.len(), 1);
    let keys: Vec<_> = groups[0]
        .shortcuts
        .iter()
        .map(|s| s.keys.as_str())
        .collect();
    assert_eq!(
        keys,
        [
            "Enter",
            "Up/Down",
            "Ctrl-Y",
            "Ctrl-U",
            "Tab",
            "Up/Down/Left/Right",
            "Enter/Space",
            "F2",
            "Ctrl-T",
            "Ctrl-P/Ctrl-N",
            "Ctrl-K",
            "Esc"
        ]
    );
    assert!(groups[0].shortcuts.iter().all(|s| !s.what.is_empty()));
}

#[test]
fn keys_calculate_and_copy_only_when_the_work_area_has_the_focus() {
    let mut panel = panel();
    type_in(&mut panel, "6*7");
    press(
        &mut panel,
        KeyCode::Enter,
        KeyModifiers::NONE,
        Focus::Sidebar,
    );
    assert_eq!(
        panel.calculator.input(),
        "6*7",
        "the sidebar's keys are not ours"
    );
    press(&mut panel, KeyCode::Enter, KeyModifiers::NONE, Focus::Work);
    assert_eq!(panel.calculator.history().iter().count(), 1);
    press(
        &mut panel,
        KeyCode::Char('y'),
        KeyModifiers::CONTROL,
        Focus::Sidebar,
    );
    assert_eq!(panel.take_clipboard(), None);
    press(
        &mut panel,
        KeyCode::Char('y'),
        KeyModifiers::CONTROL,
        Focus::Work,
    );
    assert_eq!(panel.take_clipboard().as_deref(), Some("42"));
    assert_eq!(panel.take_clipboard(), None);
}

#[test]
fn a_key_that_means_nothing_changes_nothing() {
    let mut panel = panel();
    type_in(&mut panel, "1");
    press(&mut panel, KeyCode::Tab, KeyModifiers::NONE, Focus::Work);
    press(&mut panel, KeyCode::F(5), KeyModifiers::NONE, Focus::Work);
    assert_eq!(panel.calculator.input(), "1");
}

#[test]
fn escape_clears_and_then_gives_the_focus_back_once() {
    let mut panel = panel();
    type_in(&mut panel, "12");
    press(&mut panel, KeyCode::Esc, KeyModifiers::NONE, Focus::Work);
    assert!(!panel.take_focus_release());
    press(&mut panel, KeyCode::Esc, KeyModifiers::NONE, Focus::Work);
    assert!(panel.take_focus_release());
    assert!(!panel.take_focus_release());
}

#[test]
fn q_is_a_letter_for_the_line_and_not_a_way_out() {
    let mut panel = panel();
    type_in(&mut panel, "q");
    assert_eq!(panel.calculator.input(), "q");
    assert!(!panel.take_focus_release());
}

#[test]
fn the_mark_is_the_one_of_the_catalog() {
    assert_eq!(mark_of("."), DecimalMark::Dot);
    assert_eq!(mark_of(","), DecimalMark::Comma);
    assert_eq!(mark_of(" , "), DecimalMark::Comma);
    assert_eq!(mark_of(""), DecimalMark::Dot);
    assert_eq!(mark_of("x"), DecimalMark::Dot);
}

#[test]
fn it_draws_inside_the_area_it_is_given() {
    let mut panel = panel();
    type_in(&mut panel, "2+2");
    let mut terminal = Terminal::new(TestBackend::new(40, 8)).unwrap();
    terminal
        .draw(|frame| panel.draw(frame, frame.area()))
        .unwrap();
    let row: String = (0..40)
        .map(|x| terminal.backend().buffer()[(x, 1)].symbol().to_owned())
        .collect();
    assert!(row.trim_end().ends_with("= 4"), "{row:?}");
}

#[test]
fn f2_switches_the_view_and_ctrl_t_the_angle_and_the_memory_has_its_keys() {
    let mut panel = panel();
    press(&mut panel, KeyCode::F(2), KeyModifiers::NONE, Focus::Work);
    assert_eq!(panel.calculator.view(), crate::state::View::Scientific);
    press(
        &mut panel,
        KeyCode::F(2),
        KeyModifiers::NONE,
        Focus::Sidebar,
    );
    assert_eq!(panel.calculator.view(), crate::state::View::Scientific);
    press(
        &mut panel,
        KeyCode::Char('t'),
        KeyModifiers::CONTROL,
        Focus::Work,
    );
    assert_eq!(panel.calculator.angle(), crate::Angle::Radians);
    type_in(&mut panel, "8");
    press(
        &mut panel,
        KeyCode::Char('p'),
        KeyModifiers::CONTROL,
        Focus::Work,
    );
    assert_eq!(panel.calculator.memory_shown().as_deref(), Some("8"));
    press(
        &mut panel,
        KeyCode::Char('n'),
        KeyModifiers::CONTROL,
        Focus::Work,
    );
    assert_eq!(panel.calculator.memory_shown(), None);
    press(
        &mut panel,
        KeyCode::Char('p'),
        KeyModifiers::CONTROL,
        Focus::Work,
    );
    press(
        &mut panel,
        KeyCode::Char('k'),
        KeyModifiers::CONTROL,
        Focus::Work,
    );
    assert_eq!(panel.calculator.memory_shown(), None);
}
