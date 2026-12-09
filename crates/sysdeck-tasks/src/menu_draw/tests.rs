use crossterm::event::KeyCode;
use ratatui::{Terminal, backend::TestBackend, style::Modifier};

use sysdeck_core::host::signal::Signal;

use super::*;
use crate::{menu::SignalMenu, signal_text::description, signals::Target};

fn menu() -> SignalMenu {
    SignalMenu::new(Target {
        pid: 42,
        start_ticks: 9000,
        name: "sshd".into(),
    })
}

fn render(menu: &SignalMenu, width: u16, height: u16) -> String {
    let mut term = Terminal::new(TestBackend::new(width, height)).unwrap();
    term.draw(|f| draw(f, f.area(), menu)).unwrap();
    term.backend().to_string()
}

#[test]
fn the_menu_names_the_process_and_lists_every_signal_with_its_words() {
    let out = render(&menu(), 80, 20);
    assert!(out.contains("Send a signal to 42 (sshd)"), "{out}");
    for signal in Signal::ALL {
        assert!(
            out.contains(signal.name()),
            "{} missing in {out}",
            signal.name()
        );
        assert!(out.contains(&description(signal)), "{signal:?}: {out}");
    }
    assert!(out.contains("Enter: choose"), "{out}");
}

#[test]
fn the_highlighted_signal_is_the_only_one_reversed() {
    let mut menu = menu();
    menu.handle_key(KeyCode::Down);
    let lines = lines(&menu);
    let reversed: Vec<bool> = lines
        .iter()
        .take(Signal::ALL.len())
        .map(|l| l.style.add_modifier.contains(Modifier::REVERSED))
        .collect();
    let mut expected = vec![false; Signal::ALL.len()];
    expected[1] = true;
    assert_eq!(reversed, expected);
}

#[test]
fn confirming_asks_the_question_for_that_signal() {
    let mut menu = menu();
    menu.handle_key(KeyCode::Down);
    menu.handle_key(KeyCode::Enter);
    let out = render(&menu, 80, 20);
    assert!(out.contains("Send SIGKILL to 42 (sshd)?"), "{out}");
    assert!(out.contains("y/Enter: send"), "{out}");
    assert!(!out.contains("Enter: choose"), "{out}");
}

#[test]
fn the_menu_is_centered_in_the_area_it_is_given() {
    let out = render(&menu(), 100, 24);
    let rows: Vec<&str> = out.lines().collect();
    let top = rows.iter().position(|l| l.contains('╭')).unwrap();
    let bottom = rows.iter().position(|l| l.contains('╰')).unwrap();
    assert!(top > 0 && bottom < 23, "{out}");
    let column = rows[top].find('╭').unwrap();
    assert!(column > 10, "{column}");
}

#[test]
fn the_box_is_as_wide_as_its_longest_line_plus_the_border_and_a_space() {
    let menu = menu();
    let longest = lines(&menu).iter().map(|l| l.width()).max().unwrap();
    let out = render(&menu, 120, 30);
    let top = out.lines().find(|l| l.contains('╭')).unwrap();
    let from = top.find('╭').unwrap();
    let to = top.find('╮').unwrap() + '╮'.len_utf8();
    assert_eq!(
        top[from..to].chars().count(),
        longest + BORDER as usize + 1,
        "{out}"
    );
}

#[test]
fn the_box_is_as_tall_as_its_lines_plus_the_border() {
    // Nine signals, a blank and the help line.
    let out = render(&menu(), 100, 30);
    let rows: Vec<&str> = out.lines().collect();
    let top = rows.iter().position(|l| l.contains('╭')).unwrap();
    let bottom = rows.iter().position(|l| l.contains('╰')).unwrap();
    assert_eq!(bottom - top + 1, 9 + 2 + BORDER as usize, "{out}");
}

#[test]
fn a_small_area_does_not_panic() {
    for (width, height) in [(1, 1), (6, 3), (20, 8), (40, 12)] {
        render(&menu(), width, height);
    }
}

#[test]
fn centering_puts_equal_space_on_both_sides() {
    let place = centered(Rect::new(2, 3, 30, 20), 20, 10);
    assert_eq!((place.x, place.y), (7, 8));
    assert_eq!(
        centered(Rect::new(0, 0, 20, 10), 20, 10),
        Rect::new(0, 0, 20, 10)
    );
}

#[test]
fn a_click_on_a_choice_moves_to_it_and_presses_enter() {
    let mut term = Terminal::new(TestBackend::new(80, 20)).unwrap();
    click::clear();
    term.draw(|f| draw(f, f.area(), &menu())).unwrap();
    let regions = click::take();

    let sends: Vec<Vec<KeyCode>> = regions
        .iter()
        .map(|r| r.keys.clone())
        .filter(|keys| keys.last() == Some(&KeyCode::Enter) && keys.len() > 1)
        .collect();
    assert_eq!(
        sends.len(),
        Signal::ALL.len() - 1,
        "every choice but the highlighted one is reached by moving: {sends:?}"
    );
    assert_eq!(sends[0], [KeyCode::Down, KeyCode::Enter]);
    assert!(
        regions.iter().any(|r| r.keys == [KeyCode::Enter]),
        "the highlighted one is chosen with Enter alone"
    );
}

#[test]
fn the_keys_below_the_choices_can_be_clicked() {
    let mut term = Terminal::new(TestBackend::new(80, 20)).unwrap();
    click::clear();
    term.draw(|f| draw(f, f.area(), &menu())).unwrap();

    let regions = click::take();

    assert!(
        regions.iter().any(|r| r.keys == [KeyCode::Esc]),
        "{regions:?}"
    );
}
