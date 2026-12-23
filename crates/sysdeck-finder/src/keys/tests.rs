#![allow(clippy::unwrap_used)]

use crossterm::event::{KeyEventKind, KeyEventState};

use super::*;
use crate::job::Request;

fn key(code: KeyCode, modifiers: KeyModifiers) -> KeyEvent {
    KeyEvent {
        code,
        modifiers,
        kind: KeyEventKind::Press,
        state: KeyEventState::NONE,
    }
}

fn plain(code: KeyCode) -> Option<Action> {
    action_of(key(code, KeyModifiers::NONE))
}

#[test]
fn every_key_that_does_something_asks_for_it() {
    assert_eq!(plain(KeyCode::Char('a')), Some(Action::Type('a')));
    assert_eq!(plain(KeyCode::Char('y')), Some(Action::Type('y')));
    assert_eq!(plain(KeyCode::Char('q')), Some(Action::Type('q')));
    assert_eq!(plain(KeyCode::Backspace), Some(Action::Backspace));
    assert_eq!(plain(KeyCode::Esc), Some(Action::Escape));
    assert_eq!(plain(KeyCode::Up), Some(Action::Up));
    assert_eq!(plain(KeyCode::Down), Some(Action::Down));
    assert_eq!(plain(KeyCode::PageUp), Some(Action::PageUp));
    assert_eq!(plain(KeyCode::PageDown), Some(Action::PageDown));
    assert_eq!(plain(KeyCode::Enter), Some(Action::Reveal));
    assert_eq!(plain(KeyCode::Tab), None);
    assert_eq!(plain(KeyCode::Left), None);
    assert_eq!(plain(KeyCode::F(1)), None);
}

#[test]
fn each_command_needs_control_and_no_alt_and_is_a_letter_without_them() {
    for (letter, command) in [
        ('y', Action::Copy),
        ('r', Action::ScanNow),
        ('u', Action::ClearLine),
    ] {
        let with = |modifiers| action_of(key(KeyCode::Char(letter), modifiers));
        assert_eq!(with(KeyModifiers::NONE), Some(Action::Type(letter)));
        assert_eq!(with(KeyModifiers::SHIFT), Some(Action::Type(letter)));
        assert_eq!(with(KeyModifiers::CONTROL), Some(command));
        assert_eq!(
            with(KeyModifiers::CONTROL | KeyModifiers::SHIFT),
            Some(command)
        );
        assert_eq!(with(KeyModifiers::ALT), None);
        assert_eq!(with(KeyModifiers::CONTROL | KeyModifiers::ALT), None);
    }
}

#[test]
fn the_control_keys_that_mean_nothing_here_are_not_text() {
    for letter in ['c', 'q', 'a', 'z', '1'] {
        assert_eq!(
            action_of(key(KeyCode::Char(letter), KeyModifiers::CONTROL)),
            None,
            "{letter}"
        );
    }
}

#[test]
fn an_action_does_what_its_name_says() {
    let mut finder = Finder::new();
    let mut requests = finder.waiting.take().unwrap();
    for action in [Action::Type('a'), Action::Type('b'), Action::Backspace] {
        finder.act(action);
    }
    assert_eq!(finder.query, "a");
    finder.act(Action::ClearLine);
    assert_eq!(finder.query, "");
    finder.act(Action::ScanNow);
    finder.act(Action::Copy);
    finder.act(Action::Up);
    finder.act(Action::Down);
    finder.act(Action::PageUp);
    finder.act(Action::PageDown);
    finder.act(Action::Escape);
    assert!(finder.take_release());
    let mut kinds = Vec::new();
    while let Ok(request) = requests.try_recv() {
        kinds.push(request);
    }
    assert!(kinds.contains(&Request::Scan));
}

#[test]
fn the_page_is_ten_rows() {
    let mut finder = Finder::new();
    let _requests = finder.waiting.take().unwrap();
    finder.act(Action::Type('a'));
    finder.apply(Box::new(crate::job::Message::Results {
        seq: 1,
        rows: (0..30)
            .map(|n| crate::model::Row {
                path: n.to_string(),
                kind: sysdeck_finder_index::Kind::File,
            })
            .collect(),
    }));
    finder.act(Action::PageDown);
    assert_eq!(finder.selected, 10);
    finder.act(Action::PageDown);
    finder.act(Action::PageDown);
    finder.act(Action::PageDown);
    assert_eq!(finder.selected, 29);
    finder.act(Action::PageUp);
    assert_eq!(finder.selected, 19);
}

#[test]
fn up_goes_to_the_result_before_and_down_to_the_one_after() {
    let mut finder = Finder::new();
    let _requests = finder.waiting.take().unwrap();
    finder.act(Action::Type('a'));
    finder.apply(Box::new(crate::job::Message::Results {
        seq: 1,
        rows: (0..5)
            .map(|n| crate::model::Row {
                path: n.to_string(),
                kind: sysdeck_finder_index::Kind::File,
            })
            .collect(),
    }));
    finder.act(Action::Down);
    finder.act(Action::Down);
    assert_eq!(finder.selected, 2);
    finder.act(Action::Up);
    assert_eq!(finder.selected, 1);
    finder.act(Action::Up);
    finder.act(Action::Up);
    assert_eq!(finder.selected, 0);
}
