//! apt's repositories, read from their files.

use crossterm::event::KeyCode;
use sysdeck_core::repository::apt::{Entry, blocks};
use sysdeck_packagekit::{Exit, Finished};
use sysdeck_panel::PanelView;

use super::*;
use crate::testing::{press, ready, sent};
use crate::{act::Act, job::Request};

const UBUNTU: &str = "ubuntu;24.04;x86_64";
const STANZA: &str = "Types: deb\nURIs: http://deb.example/ubuntu\nSuites: noble\nComponents: main\nSigned-By: /k.gpg\n";

fn entry(file: &str) -> Entry {
    Entry {
        file: file.into(),
        block: blocks(STANZA, true).remove(0),
    }
}

fn in_apt() -> PackagesPanel {
    let mut panel = ready(UBUNTU);
    panel.daemon.as_mut().unwrap().backend = "apt".into();
    press(&mut panel, KeyCode::Char('R'));
    assert_eq!(sent(&mut panel), [Request::AptRepos]);
    panel.apply(Box::new(Message::AptRepos(vec![
        entry("sources.list.d/ubuntu.sources"),
        entry("sources.list.d/sysdeck-acme.sources"),
    ])));
    panel
}

fn confirming(panel: &PackagesPanel) -> &Act {
    match &panel.stage {
        Stage::Confirming(act, None) => act,
        other => panic!("a question was expected: {other:?}"),
    }
}

#[test]
fn they_are_listed_by_file_and_switched_with_space() {
    let mut panel = in_apt();
    let listed = panel.repos.as_ref().unwrap().all();
    assert_eq!(listed[0].id, "ubuntu.sources");
    assert_eq!(
        listed[0].description,
        "deb http://deb.example/ubuntu noble main"
    );
    press(&mut panel, KeyCode::Char(' '));
    let off = Act::AptToggle {
        file: "sources.list.d/ubuntu.sources".into(),
        was: STANZA.into(),
        enabled: false,
    };
    assert_eq!(*confirming(&panel), off);
}

#[test]
fn deleting_says_the_exact_entry_and_what_sysdeck_added_goes_with_its_key() {
    let mut panel = in_apt();
    press(&mut panel, KeyCode::Char('x'));
    let delete = Act::AptDelete {
        file: "sources.list.d/ubuntu.sources".into(),
        was: STANZA.into(),
    };
    assert_eq!(*confirming(&panel), delete);
    press(&mut panel, KeyCode::Char('y'));
    assert_eq!(sent(&mut panel), [Request::Apply(delete)]);

    let mut panel = in_apt();
    press(&mut panel, KeyCode::Char('j'));
    press(&mut panel, KeyCode::Char('x'));
    assert_eq!(*confirming(&panel), Act::RemoveAdded("acme".into()));
}

#[test]
fn editing_shows_the_fields_and_asks_before_changing_one() {
    let mut panel = in_apt();
    press(&mut panel, KeyCode::Char('e'));
    assert!(panel.editing.is_some() && sent(&mut panel).is_empty());
    // Types, URIs, then Suites.
    press(&mut panel, KeyCode::Down);
    press(&mut panel, KeyCode::Down);
    press(&mut panel, KeyCode::Backspace);
    press(&mut panel, KeyCode::Char('x'));
    press(&mut panel, KeyCode::Enter);
    match confirming(&panel) {
        Act::AptEdit { changes, was, .. } => {
            assert_eq!(changes.0, [("Suites".to_owned(), "noblx".to_owned())]);
            assert_eq!(was, STANZA);
        }
        other => panic!("an edit was expected: {other:?}"),
    }
}

#[test]
fn leaving_after_a_change_refreshes_the_package_lists() {
    let mut panel = in_apt();
    press(&mut panel, KeyCode::Char(' '));
    press(&mut panel, KeyCode::Char('y'));
    let _ = sent(&mut panel);
    panel.apply(Box::new(Message::Done(Ok(Finished {
        exit: Exit::Success,
        error: None,
    }))));
    assert_eq!(sent(&mut panel), [Request::AptRepos]);
    press(&mut panel, KeyCode::Esc);
    assert!(sent(&mut panel).is_empty(), "that closed what was done");
    press(&mut panel, KeyCode::Esc);
    assert_eq!(sent(&mut panel), [Request::Apply(Act::Refresh)]);
}
