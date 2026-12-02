//! Marks, the register, the questions and what is asked of the disk.

use std::sync::Arc;

use super::{
    tests::{disk, home, names, panel_on, press, pump, typed, under},
    *,
};
use crate::fake::{MemoryFs, file};

const SPACE: KeyCode = KeyCode::Char(' ');

fn ch(c: char) -> KeyCode {
    KeyCode::Char(c)
}

/// The operations the disk was asked for, in order.
fn asked(disk: &MemoryFs) -> Vec<String> {
    disk.log()
        .into_iter()
        .filter(|line| line.starts_with("operate"))
        .collect()
}

#[test]
fn space_marks_the_entry_and_goes_down_and_u_clears_the_marks() {
    let (mut panel, disk) = home();
    press(&mut panel, &disk, &[SPACE, SPACE]);
    assert_eq!(under(&panel), "shortcut");
    assert_eq!(panel.work.marks.len(), 2);
    press(&mut panel, &disk, &[KeyCode::Up, SPACE]);
    assert!(!panel.work.marks.contains("bob"), "the same key unmarks");
    press(&mut panel, &disk, &[ch('u')]);
    assert!(panel.work.marks.is_empty());
}

#[test]
fn the_star_marks_what_is_shown_and_going_to_another_folder_clears_the_marks() {
    let (mut panel, disk) = home();
    press(&mut panel, &disk, &[ch('*')]);
    assert_eq!(panel.work.marks.len(), names(&panel).len());
    assert!(!panel.work.marks.contains(".bashrc"));
    press(&mut panel, &disk, &[KeyCode::Enter]);
    assert!(panel.work.marks.is_empty());
}

#[test]
fn y_then_p_copies_into_another_folder_and_the_register_stays() {
    let (mut panel, disk) = home();
    press(
        &mut panel,
        &disk,
        &[ch('y'), KeyCode::Down, KeyCode::Enter, ch('p')],
    );
    let log = asked(&disk);
    assert_eq!(log.len(), 1);
    assert!(
        log[0].contains("Paste") && log[0].contains("cut: false"),
        "{log:?}"
    );
    assert!(log[0].contains("\"/home\"") && log[0].contains("\"/home/bob\""));
    assert!(log[0].contains("\"ana\""));
    assert!(panel.work.register.is_some());
    assert_eq!(panel.work.info.as_deref(), Some("1 copied"));
}

#[test]
fn x_then_p_moves_and_the_register_is_emptied_once_it_worked() {
    let (mut panel, disk) = home();
    press(
        &mut panel,
        &disk,
        &[ch('x'), KeyCode::Down, KeyCode::Enter, ch('p')],
    );
    assert!(asked(&disk)[0].contains("cut: true"));
    assert!(panel.work.register.is_none());
    press(&mut panel, &disk, &[ch('p')]);
    assert!(panel.notice.is_some(), "nothing left to paste");
}

#[test]
fn what_was_refused_leaves_the_register_and_says_why() {
    let disk = Arc::new(disk().refusing("no space left"));
    let mut panel = panel_on(&disk, "/home");
    press(
        &mut panel,
        &disk,
        &[ch('x'), KeyCode::Down, KeyCode::Enter, ch('p')],
    );
    assert!(panel.work.register.is_some());
    assert_eq!(panel.notice.as_deref(), Some("Not done: no space left"));
}

#[test]
fn the_marked_entries_are_what_is_copied_not_the_one_under_the_cursor() {
    let (mut panel, disk) = home();
    press(&mut panel, &disk, &[SPACE, KeyCode::Down, ch('y')]);
    assert!(panel.work.marks.is_empty(), "taking them clears the marks");
    let register = panel.work.register.as_ref().unwrap();
    assert_eq!(register.count(), 1);
    press(&mut panel, &disk, &[ch('p')]);
    assert!(asked(&disk)[0].contains("\"ana\"") && !asked(&disk)[0].contains("\"bob\""));
}

#[test]
fn a_new_name_makes_a_file_and_one_ending_in_a_slash_a_folder() {
    let (mut panel, disk) = home();
    press(&mut panel, &disk, &[ch('a')]);
    assert!(panel.captures_text());
    typed(&mut panel, &disk, "todo.txt");
    press(&mut panel, &disk, &[KeyCode::Enter, ch('a')]);
    typed(&mut panel, &disk, "docs2/");
    press(&mut panel, &disk, &[KeyCode::Enter]);
    let log = asked(&disk);
    assert!(log[0].contains("todo.txt") && log[0].contains("is_folder: false"));
    assert!(log[1].contains("docs2") && log[1].contains("is_folder: true"));
    assert!(!log[1].contains("docs2/"));
}

#[test]
fn a_bad_or_taken_name_is_told_and_nothing_is_asked() {
    let (mut panel, disk) = home();
    for (name, said) in [
        ("a/b", "slash"),
        ("..", "place"),
        ("notes.txt", "already here"),
        (".bashrc", "already here"),
    ] {
        press(&mut panel, &disk, &[ch('a')]);
        typed(&mut panel, &disk, name);
        press(&mut panel, &disk, &[KeyCode::Enter]);
        let notice = panel.notice.clone().unwrap();
        assert!(notice.contains(said), "{name}: {notice}");
    }
    assert!(asked(&disk).is_empty());
}

#[test]
fn rename_starts_from_the_name_it_has_and_asks_for_the_new_one() {
    let (mut panel, disk) = home();
    press(&mut panel, &disk, &[ch('R')]);
    press(&mut panel, &disk, &[KeyCode::Backspace; 3]);
    typed(&mut panel, &disk, "zed");
    press(&mut panel, &disk, &[KeyCode::Enter]);
    let log = asked(&disk);
    assert!(
        log[0].contains("Rename")
            && log[0].contains("from: \"ana\"")
            && log[0].contains("to: \"zed\"")
    );
}

#[test]
fn renaming_to_the_same_name_or_giving_up_asks_nothing() {
    let (mut panel, disk) = home();
    press(&mut panel, &disk, &[ch('R'), KeyCode::Enter]);
    press(&mut panel, &disk, &[ch('R'), KeyCode::Esc]);
    assert!(!panel.captures_text());
    assert!(asked(&disk).is_empty());
    assert!(panel.work.confirm.is_none());
}

#[test]
fn the_trash_asks_for_a_yes_and_any_other_key_is_a_no() {
    let (mut panel, disk) = home();
    press(&mut panel, &disk, &[ch('d')]);
    assert!(panel.captures_text());
    press(&mut panel, &disk, &[ch('n')]);
    assert!(!panel.captures_text() && asked(&disk).is_empty());
    press(&mut panel, &disk, &[ch('d'), ch('y')]);
    let log = asked(&disk);
    assert!(log[0].contains("Trash") && log[0].contains("\"ana\""));
    assert_eq!(panel.work.info.as_deref(), Some("1 sent to the trash"));
}

#[test]
fn the_trash_takes_all_that_is_marked() {
    let (mut panel, disk) = home();
    press(&mut panel, &disk, &[SPACE, SPACE, ch('d')]);
    let question = panel.work.confirm.as_ref().unwrap().question.clone();
    assert!(question.contains('2'), "{question}");
    press(&mut panel, &disk, &[ch('y')]);
    assert!(asked(&disk)[0].contains("\"ana\"") && asked(&disk)[0].contains("\"bob\""));
}

#[test]
fn deleting_for_good_needs_the_word_typed() {
    let (mut panel, disk) = home();
    press(&mut panel, &disk, &[ch('D')]);
    typed(&mut panel, &disk, "no");
    press(&mut panel, &disk, &[KeyCode::Enter]);
    assert!(asked(&disk).is_empty());
    assert_eq!(panel.notice.as_deref(), Some("Nothing was deleted"));
    press(&mut panel, &disk, &[ch('D')]);
    typed(&mut panel, &disk, "YES");
    press(&mut panel, &disk, &[KeyCode::Enter]);
    assert!(asked(&disk)[0].contains("Remove"));
    press(&mut panel, &disk, &[ch('D'), KeyCode::Esc]);
    assert!(panel.work.confirm.is_none());
}

#[test]
fn an_entry_whose_name_cannot_be_shown_exactly_is_not_touched() {
    let mut odd = file("a?b", 1);
    odd.exact = false;
    let disk = Arc::new(MemoryFs::default().folder("/d", vec![odd]));
    let mut panel = panel_on(&disk, "/d");
    for key in [ch('d'), ch('D'), ch('y'), ch('x'), ch('R')] {
        press(&mut panel, &disk, &[key]);
        assert!(panel.work.confirm.is_none() && panel.typing.is_none());
    }
    assert!(panel.notice.as_deref().unwrap().contains("exactly"));
}

#[test]
fn one_operation_at_a_time() {
    let (mut panel, disk) = home();
    panel.handle_key(ch('y'), Focus::Work);
    panel.handle_key(ch('p'), Focus::Work);
    assert!(panel.work.info.is_some(), "working");
    panel.handle_key(ch('p'), Focus::Work);
    assert!(panel.notice.as_deref().unwrap().contains("still"));
    pump(&mut panel, &disk);
    assert_eq!(asked(&disk).len(), 1);
}

#[test]
fn the_mouse_is_ignored_while_a_yes_is_asked() {
    let (mut panel, disk) = home();
    press(&mut panel, &disk, &[ch('d')]);
    let click = crossterm::event::MouseEvent {
        kind: crossterm::event::MouseEventKind::ScrollDown,
        column: 1,
        row: 1,
        modifiers: crossterm::event::KeyModifiers::NONE,
    };
    panel.handle_mouse(click);
    assert_eq!(under(&panel), "ana");
}

#[test]
fn the_operations_are_in_the_help() {
    let keys: Vec<String> = keys::shortcut_groups()
        .iter()
        .flat_map(|g| g.shortcuts.iter().map(|s| s.keys.to_string()))
        .collect();
    for wanted in ["Space", "*", "u", "y", "x", "p", "a", "R", "d", "D"] {
        assert!(keys.iter().any(|k| k == wanted), "{wanted}");
    }
}
