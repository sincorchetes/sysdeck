//! Marking several packages and changing them together.

use crossterm::event::KeyCode;
use sysdeck_packagekit::{Change, Exit, Finished, Info};

use super::*;
use crate::{
    act::Act,
    job::Request,
    testing::{package, press, ready, sent},
};

/// `bash` and `zsh` installed marked, then a search where `vim` and `nano` are marked too.
fn marked() -> PackagesPanel {
    let mut panel = ready(FEDORA);
    press(&mut panel, KeyCode::Char(' '));
    press(&mut panel, KeyCode::Char(' '));
    panel.show(Query::Search("editor".into()));
    let _ = sent(&mut panel);
    panel.apply(Box::new(Message::List {
        query: Query::Search("editor".into()),
        result: Ok(vec![
            package(Info::Available, "vim", "9.1"),
            package(Info::Available, "nano", "8.0"),
        ]),
    }));
    press(&mut panel, KeyCode::Char(' '));
    press(&mut panel, KeyCode::Char(' '));
    panel
}

fn names(packages: &[sysdeck_packagekit::Package]) -> Vec<&str> {
    packages.iter().map(|p| p.id.name()).collect()
}

fn planned(panel: &mut PackagesPanel) -> Change {
    match sent(panel).as_slice() {
        [Request::Plan(Act::Packages(change))] => change.clone(),
        other => panic!("a plan was expected: {other:?}"),
    }
}

fn ids(change: &Change) -> Vec<&str> {
    change.ids().iter().map(|id| id.name()).collect()
}

#[test]
fn marks_stay_while_searching_and_can_be_looked_at_alone() {
    let mut panel = marked();
    assert_eq!(names(&panel.marked), ["bash", "zsh", "nano", "vim"]);
    press(&mut panel, KeyCode::Char('m'));
    assert_eq!(names(panel.visible()), ["bash", "zsh", "nano", "vim"]);
    press(&mut panel, KeyCode::Char('m'));
    assert_eq!(names(panel.visible()), ["nano", "vim"]);
    press(&mut panel, KeyCode::Char('u'));
    assert!(panel.marked.is_empty());
    press(&mut panel, KeyCode::Char('m'));
    assert!(!panel.only_marked && !panel.notice.as_ref().unwrap().1);
}

#[test]
fn i_installs_the_marked_that_are_not_installed_and_x_removes_those_that_are() {
    let mut panel = marked();
    press(&mut panel, KeyCode::Char('i'));
    let install = planned(&mut panel);
    assert!(matches!(install, Change::Install(_)));
    assert_eq!(ids(&install), ["nano", "vim"]);

    let mut panel = marked();
    press(&mut panel, KeyCode::Char('x'));
    let remove = planned(&mut panel);
    assert!(matches!(remove, Change::Remove(_)));
    assert_eq!(ids(&remove), ["bash", "zsh"]);
}

#[test]
fn what_was_changed_loses_its_mark_and_the_rest_keeps_it() {
    let mut panel = marked();
    press(&mut panel, KeyCode::Char('i'));
    let change = planned(&mut panel);
    panel.apply(Box::new(Message::Plan {
        act: Act::Packages(change),
        result: Ok(vec![]),
    }));
    press(&mut panel, KeyCode::Char('y'));
    let _ = sent(&mut panel);
    panel.apply(Box::new(Message::Done(Ok(Finished {
        exit: Exit::Success,
        error: None,
    }))));
    assert_eq!(names(&panel.marked), ["bash", "zsh"]);
    assert!(panel.notice.as_ref().unwrap().0.contains("2 packages"));
}

#[test]
fn with_nothing_marked_the_one_under_the_cursor_is_changed() {
    let mut panel = ready(FEDORA);
    press(&mut panel, KeyCode::Char('i'));
    assert!(sent(&mut panel).is_empty(), "bash is installed");
    press(&mut panel, KeyCode::Char('x'));
    assert_eq!(ids(&planned(&mut panel)), ["bash"]);

    let mut panel = ready(FEDORA);
    press(&mut panel, KeyCode::Char(' '));
    press(&mut panel, KeyCode::Char('k'));
    press(&mut panel, KeyCode::Char(' '));
    assert!(panel.marked.is_empty(), "marking again unmarks");
}
