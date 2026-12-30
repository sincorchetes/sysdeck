#![allow(clippy::unwrap_used)]

use std::cell::RefCell;
use std::io;
use std::rc::Rc;

use super::*;

/// Where the answer is written, kept to be read by the test, and how often it was flushed.
#[derive(Clone, Default)]
struct Said(Rc<RefCell<(Vec<u8>, u32)>>);

impl Write for Said {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.borrow_mut().0.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.borrow_mut().1 += 1;
        Ok(())
    }
}

impl Said {
    fn bytes(&self) -> Vec<u8> {
        self.0.borrow().0.clone()
    }

    fn flushes(&self) -> u32 {
        self.0.borrow().1
    }
}

/// A box that asks about the screen, what it says, and what keeps it open: the box holds the
/// other reference to it while it is there.
fn asking() -> (Asking<Said, Rc<()>>, Said, Rc<()>) {
    let (said, open) = (Said::default(), Rc::new(()));
    let asking = Asking::new(Asked::Screen, said.clone(), open.clone()).at_once();
    (asking, said, open)
}

fn is_open(open: &Rc<()>) -> bool {
    Rc::strong_count(open) == 2
}

/// The two answers as they are shown: the fifth and sixth lines.
fn answers<O: 'static>(asking: &Asking<Said, O>) -> [String; 2] {
    let lines = asking.lines().unwrap();
    [lines[4].0.clone(), lines[5].0.clone()]
}

#[test]
fn no_is_the_first_answer_and_the_one_chosen_when_the_box_opens() {
    let (asking, said, open) = asking();
    assert_eq!(answers(&asking), ["> Do not record", "  Record"]);
    assert!(said.bytes().is_empty());
    assert!(is_open(&open));
}

#[test]
fn enter_alone_is_no_and_the_box_goes() {
    let (mut asking, said, open) = asking();
    assert!(asking.key(Key::Enter));
    assert_eq!(said.bytes(), b"n");
    assert_eq!(said.flushes(), 1);
    assert_eq!(asking.lines(), None);
    assert!(!is_open(&open));
}

#[test]
fn down_and_enter_is_yes() {
    let (mut asking, said, open) = asking();
    assert!(asking.key(Key::Down));
    assert_eq!(answers(&asking), ["  Do not record", "> Record"]);
    assert!(said.bytes().is_empty(), "choosing is not answering");
    assert!(is_open(&open));
    assert!(asking.key(Key::Enter));
    assert_eq!(said.bytes(), b"y");
    assert_eq!(said.flushes(), 1);
    assert_eq!(asking.lines(), None);
    assert!(!is_open(&open));
}

#[test]
fn escape_is_no_even_with_yes_chosen() {
    let (mut asking, said, open) = asking();
    asking.key(Key::Down);
    assert!(asking.key(Key::Escape));
    assert_eq!(said.bytes(), b"n");
    assert_eq!(asking.lines(), None);
    assert!(!is_open(&open));
}

#[test]
fn up_and_down_go_to_one_answer_and_stay_there_and_tab_goes_to_the_other() {
    let (mut asking, _said, _open) = asking();
    assert!(!asking.key(Key::Up), "it is there already");
    assert!(asking.key(Key::Down));
    assert!(!asking.key(Key::Down), "it does not go round");
    assert_eq!(asking.chosen, Choice::Yes);
    assert!(asking.key(Key::Up));
    assert_eq!(asking.chosen, Choice::No);
    assert!(asking.key(Key::Tab));
    assert_eq!(asking.chosen, Choice::Yes);
    assert!(asking.key(Key::Tab));
    assert_eq!(asking.chosen, Choice::No);
}

#[test]
fn what_is_typed_chooses_and_answers_nothing() {
    let (mut asking, said, open) = asking();
    for key in [Key::Char('y'), Key::Char('\n'), Key::Backspace] {
        assert!(!asking.key(key), "{key:?}");
    }
    assert_eq!(asking.chosen, Choice::No);
    assert!(said.bytes().is_empty());
    assert!(is_open(&open));
}

#[test]
fn being_told_that_it_is_there_draws_the_box_while_the_question_is_open_and_not_after() {
    // The screen draws only what it is told changed: the program tells the box once, at the
    // start. It chooses and answers nothing.
    let (mut asking, said, open) = asking();
    assert!(asking.event(()));
    assert_eq!(asking.chosen, Choice::No);
    assert!(said.bytes().is_empty());
    assert!(is_open(&open));
    assert!(asking.key(Key::Escape));
    assert!(!asking.event(()));
    assert_eq!(said.bytes(), b"n");
}

#[test]
fn the_answer_is_one_byte_written_once_whatever_is_pressed_after_it() {
    let (mut asking, said, _open) = asking();
    asking.key(Key::Down);
    asking.key(Key::Enter);
    for key in [Key::Enter, Key::Escape, Key::Up, Key::Down, Key::Tab] {
        assert!(!asking.key(key), "{key:?}");
    }
    assert_eq!(said.bytes(), b"y");
    assert_eq!(asking.chosen, Choice::Yes);
}

#[test]
fn the_box_says_what_is_asked_and_never_a_name() {
    let said = |asked| {
        let asking = Asking::new(asked, Said::default(), ());
        let lines = asking.lines().unwrap();
        lines
            .into_iter()
            .map(|(text, _)| text)
            .collect::<Vec<String>>()
    };
    assert_eq!(
        said(Asked::Screen),
        [
            "Screen recording",
            "A program asks to record your screen.",
            "Say no if you did not ask for it in the menu of the bar.",
            "",
            "> Do not record",
            "  Record",
            "",
            "↑↓: choose · Enter: accept · Esc: do not record",
        ]
    );
    assert_eq!(said(Asked::Window)[1], "A program asks to record a window.");
    assert_eq!(
        said(Asked::Area)[1],
        "A program asks to record a part of your screen, which you will choose."
    );
}

#[test]
fn the_lines_have_the_roles_the_box_draws_them_with() {
    let (asking, _said, _open) = asking();
    let roles: Vec<Role> = asking
        .lines()
        .unwrap()
        .into_iter()
        .map(|(_, role)| role)
        .collect();
    assert_eq!(
        roles,
        [
            Role::Title,
            Role::What,
            Role::Quiet,
            Role::Gap,
            Role::Typed,
            Role::Typed,
            Role::Gap,
            Role::Quiet,
        ]
    );
}

#[test]
fn it_is_a_surface_of_its_own_name() {
    assert_eq!(<Asking<Said, ()> as Content>::NAMESPACE, "sysdeck-confirm");
}

#[test]
fn a_box_that_just_came_up_takes_no_key_but_escape() {
    let (said, open) = (Said::default(), Rc::new(()));
    let mut fresh = Asking::new(Asked::Screen, said.clone(), open.clone());
    // Down and Enter, meant for the window that had the keyboard, do nothing.
    assert!(!fresh.key(Key::Down));
    assert!(!fresh.key(Key::Tab));
    assert!(!fresh.key(Key::Enter));
    assert!(said.bytes().is_empty());
    assert_eq!(answers(&fresh), ["> Do not record", "  Record"]);
    // Escape is no, at once.
    assert!(fresh.key(Key::Escape));
    assert_eq!(said.bytes(), b"n");
    assert!(!is_open(&open));
}
