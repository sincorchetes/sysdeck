use std::sync::Arc;

use crossterm::event::KeyCode;
use sysdeck_packagekit::{Change, Error, Exit, Finished, Info};
use sysdeck_panel::PanelView;

use super::*;
use crate::{
    job::Message,
    testing::{Fake, act, opened, package, press, ready, sent},
};

mod add;
mod apt;
mod byhand;
mod edit;
mod file;
mod marks;
mod origins;
mod repos;

const FEDORA: &str = "fedora;40;x86_64";

fn typed(panel: &mut PackagesPanel, text: &str) {
    text.chars().for_each(|c| press(panel, KeyCode::Char(c)));
}

#[test]
fn opening_starts_one_job_and_waits_for_the_list() {
    let mut panel = PackagesPanel::with(Arc::new(Fake::default()));
    assert_eq!(panel.on_open().len(), 1);
    assert!(panel.on_open().is_empty(), "the job is started once");
    assert_eq!(panel.state, State::Loading);
    assert!(!panel.captures_text());
}

#[test]
fn the_list_comes_by_name_and_a_stale_answer_is_dropped() {
    let mut panel = ready(FEDORA);
    let names: Vec<&str> = panel.packages.iter().map(|p| p.id.name()).collect();
    assert_eq!(names, ["bash", "zsh"]);
    panel.apply(Box::new(Message::List {
        query: Query::Search("old".into()),
        result: Ok(vec![]),
    }));
    assert_eq!(panel.packages.len(), 2);
    press(&mut panel, KeyCode::End);
    press(&mut panel, KeyCode::Char('j'));
    assert_eq!(panel.selected, 1);
}

#[test]
fn a_search_takes_the_keys_and_asks_for_what_was_typed() {
    let mut panel = ready(FEDORA);
    press(&mut panel, KeyCode::Char('/'));
    assert!(panel.captures_text());
    typed(&mut panel, "vimx");
    press(&mut panel, KeyCode::Backspace);
    press(&mut panel, KeyCode::Enter);
    let query = Query::Search("vim".into());
    assert_eq!(sent(&mut panel), [Request::List(query.clone())]);
    assert_eq!(
        (panel.query.clone(), &panel.state),
        (query, &State::Loading)
    );

    press(&mut panel, KeyCode::Char('/'));
    typed(&mut panel, "  ");
    press(&mut panel, KeyCode::Enter);
    assert!(sent(&mut panel).is_empty(), "nothing to search for");
    press(&mut panel, KeyCode::Char('/'));
    press(&mut panel, KeyCode::Esc);
    assert!(panel.typing.is_none() && sent(&mut panel).is_empty());
}

#[test]
fn installing_another_version_takes_the_place_of_the_installed_one() {
    let mut panel = opened(FEDORA);
    press(&mut panel, KeyCode::Char('i'));
    assert!(sent(&mut panel).is_empty(), "5.2 is installed already");
    press(&mut panel, KeyCode::Char('j'));
    press(&mut panel, KeyCode::Char('i'));
    let older = Change::Replace(vec![package(Info::Available, "bash", "5.1").id]);
    assert_eq!(sent(&mut panel), [Request::Plan(act(&older))]);
}

#[test]
fn only_what_is_installed_can_be_removed() {
    let mut panel = opened(FEDORA);
    press(&mut panel, KeyCode::Char('x'));
    let change = Change::Remove(vec![package(Info::Installed, "bash", "5.2").id]);
    assert_eq!(sent(&mut panel), [Request::Plan(act(&change))]);

    let mut panel = opened(FEDORA);
    press(&mut panel, KeyCode::Char('j'));
    press(&mut panel, KeyCode::Char('x'));
    assert!(sent(&mut panel).is_empty());
    assert!(!panel.notice.unwrap().1);
}

#[test]
fn a_change_is_made_only_after_a_yes_and_then_the_list_is_read_again() {
    let mut panel = opened(FEDORA);
    press(&mut panel, KeyCode::Char('x'));
    let change = Change::Remove(vec![package(Info::Installed, "bash", "5.2").id]);
    let plan = |panel: &mut PackagesPanel| {
        panel.apply(Box::new(Message::Plan {
            act: act(&change),
            result: Ok(vec![package(Info::Removing, "bash", "5.2")]),
        }));
    };
    plan(&mut panel);
    let _ = sent(&mut panel);
    press(&mut panel, KeyCode::Enter);
    assert!(sent(&mut panel).is_empty(), "Enter is not a yes");

    press(&mut panel, KeyCode::Char('x'));
    let _ = sent(&mut panel);
    plan(&mut panel);
    press(&mut panel, KeyCode::Char('y'));
    assert_eq!(sent(&mut panel), [Request::Apply(act(&change))]);
    assert!(!panel.captures_text(), "while it runs the focus can leave");
    press(&mut panel, KeyCode::Char('c'));
    assert_eq!(sent(&mut panel), [Request::Cancel]);

    panel.apply(Box::new(Message::Done(Ok(Finished {
        exit: Exit::Success,
        error: None,
    }))));
    assert_eq!(sent(&mut panel), [Request::List(Query::Installed)]);
    assert!(panel.open.is_none() && panel.activity.is_some());
    assert!(
        panel.captures_text(),
        "what was done takes the keys until closed"
    );
    assert!(
        panel
            .notice
            .as_ref()
            .unwrap()
            .0
            .contains("bash was removed")
    );
    press(&mut panel, KeyCode::Esc);
    assert!(panel.activity.is_none());
}

#[test]
fn on_a_declarative_system_nothing_is_changed() {
    let mut panel = opened("nixos;26.05;x86_64");
    press(&mut panel, KeyCode::Char('x'));
    assert!(sent(&mut panel).is_empty());
    assert!(panel.notice.as_ref().unwrap().0.contains("NixOS"));
}

#[test]
fn without_packagekit_it_says_so_and_r_looks_again() {
    let mut panel = PackagesPanel::with(Arc::new(Fake::default()));
    panel.apply(Box::new(Message::List {
        query: Query::Installed,
        result: Err(Error::Unavailable),
    }));
    assert_eq!(panel.state, State::Unavailable);
    press(&mut panel, KeyCode::Char('r'));
    assert_eq!(
        sent(&mut panel),
        [Request::Daemon, Request::List(Query::Installed)]
    );
}
