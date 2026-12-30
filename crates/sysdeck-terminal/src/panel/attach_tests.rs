//! A stream handed over by another panel (the console of a machine), shown in a tab of its own.

use std::{
    io::{self, Cursor, Write},
    sync::{Arc, Mutex},
};

use crossterm::event::{KeyCode, KeyModifiers};
use sysdeck_panel::{Attach, PanelView};

use super::tests::{opened, output_of, press, text};
use crate::pump::Kind;

/// Where what is typed in the tab goes.
#[derive(Clone, Default)]
struct Typed(Arc<Mutex<Vec<u8>>>);

impl Write for Typed {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn stream(title: &str, typed: &Typed) -> Attach {
    Attach {
        title: title.to_owned(),
        input: Box::new(typed.clone()),
        output: Box::new(Cursor::new(Vec::new())),
    }
}

#[test]
fn a_stream_gets_a_tab_of_its_own_and_what_is_typed_in_it_goes_to_the_stream() {
    let (mut terminal, shell) = opened();
    let typed = Typed::default();
    let jobs = terminal.open_stream(stream("vm0", &typed)).unwrap();
    assert_eq!(jobs.len(), 1);
    assert_eq!(terminal.workspace.tab_count(), 2);
    output_of(&mut terminal, 2, 1, Kind::Output(b"login: ".to_vec()));
    assert!(text(&mut terminal, 60, 6).contains("login:"));
    press(&mut terminal, KeyCode::Char('r'), KeyModifiers::NONE);
    press(&mut terminal, KeyCode::Char('o'), KeyModifiers::NONE);
    // Written on a thread of its own.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
    while typed.0.lock().unwrap().len() < 2 && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(typed.0.lock().unwrap().as_slice(), b"ro");
    assert!(
        shell.lock().unwrap().written.is_empty(),
        "the shell heard nothing"
    );
}

#[test]
fn what_the_guest_prints_cannot_reach_outside_the_panel() {
    let (mut terminal, _) = opened();
    let typed = Typed::default();
    terminal.open_stream(stream("vm0", &typed)).unwrap();
    let hostile = b"hi\x1b]52;c;AAAA\x07\x1b]0;stolen\x07\x1b]2;stolen\x07 there";
    output_of(&mut terminal, 2, 1, Kind::Output(hostile.to_vec()));
    assert_eq!(
        terminal.take_clipboard(),
        None,
        "no clipboard from the guest"
    );
    let screen = text(&mut terminal, 60, 6);
    assert!(screen.contains("hi there"), "{screen}");
    assert!(
        !screen.contains("stolen") && !screen.contains("AAAA"),
        "{screen}"
    );
}

#[test]
fn the_tab_is_named_without_control_characters_and_in_few_characters() {
    let (mut terminal, _) = opened();
    let typed = Typed::default();
    terminal
        .open_stream(stream("console\u{1b}[31m of a very long name", &typed))
        .unwrap();
    let screen = text(&mut terminal, 80, 6);
    assert!(screen.contains("console"), "{screen}");
    assert!(
        !screen.contains("very long"),
        "cut to 16 characters: {screen}"
    );
    assert!(!screen.contains('\u{1b}'), "{screen:?}");
}

#[test]
fn with_no_room_for_another_tab_the_stream_is_given_back() {
    let (mut terminal, _) = opened();
    let typed = Typed::default();
    for _ in 1..crate::workspace::MAX_TABS {
        terminal.open_stream(stream("vm", &typed)).unwrap();
    }
    assert_eq!(terminal.workspace.tab_count(), crate::workspace::MAX_TABS);
    let back = terminal
        .open_stream(stream("one more", &typed))
        .unwrap_err();
    assert_eq!(back.title, "one more");
    assert_eq!(terminal.workspace.tab_count(), crate::workspace::MAX_TABS);
}

#[test]
fn nor_when_the_panes_are_all_used_even_with_few_tabs() {
    let (mut terminal, _) = opened();
    for _ in 1..crate::workspace::MAX_PANES {
        super::tests::command(&mut terminal, KeyCode::Char('-'));
    }
    assert_eq!(terminal.workspace.tab_count(), 1);
    let typed = Typed::default();
    let back = terminal.open_stream(stream("full", &typed)).unwrap_err();
    assert_eq!(back.title, "full");
    assert_eq!(terminal.workspace.tab_count(), 1);
    // One pane fewer, and it fits.
    super::tests::command(&mut terminal, KeyCode::Char('x'));
    assert!(terminal.open_stream(stream("fits", &typed)).is_ok());
}
