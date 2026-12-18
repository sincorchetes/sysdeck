//! The keys of an import: the file, what is in it, and the choice before anything is written.

use sysdeck_core::keyring::batch;
use zeroize::Zeroizing;

use super::{
    tests::{open_with_two, press, sent, type_in},
    *,
};
use crate::{
    import::{Candidate, Preview, Tried},
    job::{Done, Failure},
    secret::Secret,
};

fn candidate(name: &str, existing: Option<&str>) -> Candidate {
    Candidate {
        item: batch::Item {
            kind: "password".into(),
            name: name.into(),
            attributes: Default::default(),
            secret: Zeroizing::new("p".into()),
            notes: Zeroizing::default(),
            replaces: None,
        },
        existing: existing.map(str::to_owned),
    }
}

fn preview() -> Preview {
    Preview {
        format: "LastPass (CSV)".into(),
        candidates: vec![candidate("new", None), candidate("old", Some("a"))],
        codes: 0,
        present: 1,
        weak: 2,
        other_types: 1,
        unusable: 0,
    }
}

fn shown(panel: &mut KeyringPanel) -> String {
    use ratatui::{Terminal, backend::TestBackend};
    let mut terminal = Terminal::new(TestBackend::new(120, 30)).unwrap();
    terminal.draw(|f| panel.draw(f, f.area())).unwrap();
    terminal.backend().to_string()
}

#[test]
fn i_asks_for_the_file_and_sends_it_to_be_read() {
    let mut panel = open_with_two();
    press(&mut panel, KeyCode::Char('i'));
    assert!(panel.captures_text());
    press(&mut panel, KeyCode::Enter);
    assert!(sent(&mut panel).is_empty(), "no path, nothing sent");
    type_in(&mut panel, " ~/export.csv ");
    press(&mut panel, KeyCode::Enter);
    assert_eq!(
        sent(&mut panel),
        [Command::ReadImport {
            path: "~/export.csv".into(),
            password: None,
            key_file: String::new(),
            confirmed: false,
        }]
    );
    assert!(!panel.captures_text());
}

#[test]
fn esc_leaves_the_box_of_the_file_without_reading_anything() {
    let mut panel = open_with_two();
    press(&mut panel, KeyCode::Char('i'));
    type_in(&mut panel, "x");
    press(&mut panel, KeyCode::Esc);
    assert!(!panel.captures_text());
    assert!(sent(&mut panel).is_empty());
}

#[test]
fn a_file_that_was_read_opens_the_box_with_its_numbers() {
    let mut panel = open_with_two();
    panel.arrived(Message::Done(Ok(Done::Prepared(Box::new(preview())))));
    assert!(panel.captures_text());
    assert_eq!(panel.info, None);
    let screen = shown(&mut panel);
    for expected in [
        "What the file holds",
        "LastPass (CSV)",
        "Entries",
        "Already in the keyring",
        "Weak passwords",
        "Left out",
        "If it is there already",
    ] {
        assert!(screen.contains(expected), "{expected} in {screen}");
    }
    assert!(!screen.contains("hunter2"), "never what is held");
}

fn choose_policy(panel: &mut KeyringPanel, times: usize) {
    for _ in 0..6 {
        press(panel, KeyCode::Tab);
    }
    for _ in 0..times {
        press(panel, KeyCode::Right);
    }
}

#[test]
fn enter_writes_what_the_choice_says_and_nothing_before() {
    let mut panel = open_with_two();
    panel.arrived(Message::Done(Ok(Done::Prepared(Box::new(preview())))));
    assert!(sent(&mut panel).is_empty(), "nothing is written yet");
    press(&mut panel, KeyCode::Enter);
    let [Command::Import { items }] = &sent(&mut panel)[..] else {
        panic!("an import was expected");
    };
    assert_eq!(
        items.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(),
        ["new"]
    );
}

#[test]
fn the_choice_of_what_to_do_with_what_is_there_changes_what_is_sent() {
    for (times, names, replaces) in [
        (1, vec!["new", "old"], Some("a")),
        (2, vec!["new", "old"], None),
    ] {
        let mut panel = open_with_two();
        panel.arrived(Message::Done(Ok(Done::Prepared(Box::new(preview())))));
        choose_policy(&mut panel, times);
        press(&mut panel, KeyCode::Enter);
        let [Command::Import { items }] = &sent(&mut panel)[..] else {
            panic!("an import was expected");
        };
        let sent_names: Vec<&str> = items.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(sent_names, names, "choice {times}");
        assert_eq!(items[1].replaces.as_deref(), replaces, "choice {times}");
    }
}

#[test]
fn nothing_to_write_is_said_and_the_box_stays() {
    let mut panel = open_with_two();
    let mut all_there = preview();
    all_there.candidates = vec![candidate("old", Some("a"))];
    panel.arrived(Message::Done(Ok(Done::Prepared(Box::new(all_there)))));
    press(&mut panel, KeyCode::Enter);
    assert!(sent(&mut panel).is_empty());
    assert!(panel.captures_text());
    assert!(shown(&mut panel).contains("nothing to write"));
}

#[test]
fn esc_leaves_the_preview_and_keeps_nothing() {
    let mut panel = open_with_two();
    panel.arrived(Message::Done(Ok(Done::Prepared(Box::new(preview())))));
    press(&mut panel, KeyCode::Esc);
    assert!(!panel.captures_text());
    assert!(sent(&mut panel).is_empty());
}

#[test]
fn what_was_imported_and_why_a_file_failed_are_said() {
    let mut panel = open_with_two();
    panel.pending = 2;
    panel.arrived(Message::Done(Ok(Done::Imported {
        added: 5,
        replaced: 2,
    })));
    assert_eq!(panel.info.as_deref(), Some("Imported: 5 new, 2 replaced."));
    panel.arrived(Message::Done(Err(Failure::Import(
        "it is not a file".into(),
    ))));
    assert_eq!(
        panel.notice.as_deref(),
        Some("The file could not be imported: it is not a file")
    );
}

#[test]
fn the_choice_of_the_box_says_what_each_one_does() {
    let mut panel = open_with_two();
    panel.arrived(Message::Done(Ok(Done::Prepared(Box::new(preview())))));
    for _ in 0..6 {
        press(&mut panel, KeyCode::Tab);
    }
    // The words may wrap in the box: what is looked for is the words, with no spaces.
    let squeezed = |panel: &mut KeyringPanel| -> String {
        shown(panel)
            .chars()
            .filter(|c| !c.is_whitespace() && !matches!(*c, '│' | '"'))
            .collect()
    };
    let first = squeezed(&mut panel);
    assert!(first.contains("Leavetheonethatisthere"), "{first}");
    press(&mut panel, KeyCode::Right);
    assert!(squeezed(&mut panel).contains("Puttheoneofthefileinitsplace"));
    press(&mut panel, KeyCode::Right);
    assert!(squeezed(&mut panel).contains("Keepboth"));
}

#[test]
fn what_is_left_out_is_the_sum_of_the_kinds_and_of_what_does_not_fit() {
    let mut panel = open_with_two();
    let mut counted = preview();
    counted.other_types = 1;
    counted.unusable = 2;
    panel.arrived(Message::Done(Ok(Done::Prepared(Box::new(counted)))));
    let screen = shown(&mut panel);
    let line = screen.lines().find(|l| l.contains("Left out")).unwrap();
    assert!(line.contains(" 3 "), "{line}");
}

fn protected(panel: &mut KeyringPanel, tried: Tried) {
    panel.pending = 1;
    panel.arrived(Message::Done(Err(Failure::NeedsPassword {
        path: "/x/vault.kdbx".into(),
        tried,
        confirmed: false,
    })));
}

#[test]
fn a_protected_file_asks_for_what_opens_it_and_reads_it_again_with_that() {
    let mut panel = open_with_two();
    protected(&mut panel, Tried::Nothing);
    assert!(panel.captures_text());
    assert_eq!(panel.pending, 0);
    assert_eq!(panel.notice, None, "it is a question, not a failure");
    press(&mut panel, KeyCode::Enter);
    assert!(sent(&mut panel).is_empty(), "nothing typed, nothing sent");
    type_in(&mut panel, "hunter2");
    press(&mut panel, KeyCode::Tab);
    type_in(&mut panel, " /keys/key.keyx ");
    press(&mut panel, KeyCode::Enter);
    assert_eq!(
        sent(&mut panel),
        [Command::ReadImport {
            path: "/x/vault.kdbx".into(),
            password: Some(Secret::new("hunter2")),
            key_file: "/keys/key.keyx".into(),
            confirmed: false,
        }]
    );
}

#[test]
fn a_key_file_alone_is_enough_and_a_wrong_password_is_said() {
    let mut panel = open_with_two();
    protected(&mut panel, Tried::Wrong);
    assert!(shown(&mut panel).contains("does not open the file"));
    press(&mut panel, KeyCode::Tab);
    type_in(&mut panel, "/keys/key.keyx");
    press(&mut panel, KeyCode::Enter);
    let [
        Command::ReadImport {
            password, key_file, ..
        },
    ] = &sent(&mut panel)[..]
    else {
        panic!("a reading was expected");
    };
    assert_eq!(password, &Some(Secret::new("")));
    assert_eq!(key_file, "/keys/key.keyx");
}

#[test]
fn esc_leaves_the_protected_box_and_sends_nothing() {
    let mut panel = open_with_two();
    protected(&mut panel, Tried::Nothing);
    press(&mut panel, KeyCode::Esc);
    assert!(!panel.captures_text() && sent(&mut panel).is_empty());
}
