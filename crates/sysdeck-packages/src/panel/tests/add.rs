//! Adding a repository, and removing one that sysdeck added.

use crossterm::event::KeyCode;
use sysdeck_core::repository::Key;
use sysdeck_packagekit::Repo;
use sysdeck_panel::PanelView;

use super::*;
use crate::{
    act::Act,
    job::Request,
    testing::{in_repos, press, sent},
};

const KEY: &[u8] = include_bytes!("../../../../sysdeck-core/src/repository/testdata/one.asc");

fn typed(panel: &mut PackagesPanel, text: &str) {
    text.chars().for_each(|c| press(panel, KeyCode::Char(c)));
}

/// The dnf form open and filled.
fn filled() -> PackagesPanel {
    let mut panel = in_repos(FEDORA);
    panel.daemon.as_mut().unwrap().backend = "dnf".into();
    press(&mut panel, KeyCode::Char('n'));
    assert!(panel.adding.is_some() && panel.captures_text());
    typed(&mut panel, "acme");
    press(&mut panel, KeyCode::Down);
    typed(&mut panel, "https://e.org/r");
    press(&mut panel, KeyCode::Down);
    press(&mut panel, KeyCode::Down);
    typed(&mut panel, "https://e.org/key.asc");
    panel
}

#[test]
fn the_key_is_fetched_and_only_a_yes_to_its_fingerprint_adds() {
    let mut panel = filled();
    press(&mut panel, KeyCode::Enter);
    assert_eq!(
        sent(&mut panel),
        [Request::Key("https://e.org/key.asc".into())]
    );
    panel.apply(Box::new(Message::Key(Ok(Key::read(KEY).unwrap()))));
    let Stage::Confirming(act, None) = panel.stage.clone() else {
        panic!("the question was expected: {:?}", panel.stage);
    };
    let Act::AddRepo { new, fingerprint } = &act else {
        panic!("an addition was expected: {act:?}");
    };
    assert!(fingerprint.starts_with("4B50 3113"));
    assert_eq!((new.name.as_str(), new.signed_metadata), ("acme", true));
    assert!(
        sent(&mut panel).is_empty(),
        "nothing is asked before the yes"
    );
    press(&mut panel, KeyCode::Char('y'));
    assert_eq!(sent(&mut panel), [Request::Apply(act)]);
}

#[test]
fn anything_but_a_yes_adds_nothing() {
    let mut panel = filled();
    press(&mut panel, KeyCode::Enter);
    let _ = sent(&mut panel);
    panel.apply(Box::new(Message::Key(Ok(Key::read(KEY).unwrap()))));
    press(&mut panel, KeyCode::Enter);
    assert!(sent(&mut panel).is_empty() && panel.stage == Stage::Idle);
}

#[test]
fn a_mistake_stays_in_the_form_and_a_key_that_does_not_come_is_told() {
    let mut panel = in_repos(FEDORA);
    panel.daemon.as_mut().unwrap().backend = "dnf".into();
    press(&mut panel, KeyCode::Char('n'));
    press(&mut panel, KeyCode::Enter);
    assert!(panel.adding.is_some() && sent(&mut panel).is_empty());
    press(&mut panel, KeyCode::Esc);
    assert!(panel.adding.is_none());

    let mut panel = filled();
    press(&mut panel, KeyCode::Enter);
    panel.apply(Box::new(Message::Key(Err("no route".into()))));
    assert!(panel.adding.is_some() && panel.stage == Stage::Idle);
    assert!(panel.notice.as_ref().unwrap().0.contains("no route"));
}

#[test]
fn other_package_managers_are_told_and_what_sysdeck_added_goes_through_its_service() {
    let mut panel = in_repos(FEDORA);
    press(&mut panel, KeyCode::Char('n'));
    assert!(panel.adding.is_none() && !panel.notice.as_ref().unwrap().1);

    panel.apply(Box::new(Message::Repos(Ok(vec![
        Repo::parse("sysdeck-acme", "mine", true).unwrap(),
    ]))));
    press(&mut panel, KeyCode::Char('x'));
    let remove = Act::RemoveAdded("acme".into());
    assert_eq!(panel.stage, Stage::Confirming(remove, None));
    assert!(sent(&mut panel).is_empty(), "no PackageKit simulation");
}
