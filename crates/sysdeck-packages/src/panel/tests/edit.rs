//! Editing a repository that is there.

use crossterm::event::KeyCode;
use ratatui::{Terminal, backend::TestBackend};
use sysdeck_core::repository::edit::{Changes, Section};
use sysdeck_panel::PanelView;

use super::*;
use crate::{
    act::Act,
    job::Request,
    testing::{in_repos, press, sent},
};

const MIRRORS: &str = "https://mirrors.almalinux.org/mirrorlist/$releasever/baseos";

/// A section like AlmaLinux's, which takes its address from a mirror list.
fn baseos() -> Section {
    let pairs = [
        ("name", "BaseOS"),
        ("mirrorlist", MIRRORS),
        ("enabled", "1"),
        ("gpgcheck", "1"),
    ];
    Section {
        entries: pairs.map(|(k, v)| (k.to_owned(), v.to_owned())).to_vec(),
        commented_baseurl: Some("https://repo.example/os/".into()),
    }
}

fn editing() -> PackagesPanel {
    let mut panel = in_repos(FEDORA);
    panel.daemon.as_mut().unwrap().backend = "dnf".into();
    press(&mut panel, KeyCode::Char('e'));
    assert_eq!(sent(&mut panel), [Request::Section("epel".into())]);
    panel.apply(Box::new(Message::Section {
        id: "epel".into(),
        result: Ok(baseos()),
    }));
    assert!(panel.editing.is_some() && panel.captures_text());
    panel
}

fn typed(panel: &mut PackagesPanel, text: &str) {
    text.chars().for_each(|c| press(panel, KeyCode::Char(c)));
}

fn asked(panel: &PackagesPanel) -> (Changes, Vec<String>) {
    match &panel.stage {
        Stage::Confirming(
            Act::Edit {
                changes, details, ..
            },
            None,
        ) => (changes.clone(), details.clone()),
        other => panic!("the question was expected: {other:?}"),
    }
}

#[test]
fn the_section_is_shown_as_it_is_with_its_real_values() {
    let mut panel = editing();
    let mut terminal = Terminal::new(TestBackend::new(100, 20)).unwrap();
    terminal.draw(|f| panel.draw(f, f.area())).unwrap();
    let screen = terminal.backend().to_string();
    for wanted in [
        "name",
        "BaseOS",
        "mirrorlist",
        MIRRORS,
        "enabled",
        "gpgcheck",
        "baseurl",
        "commented",
    ] {
        assert!(screen.contains(wanted), "{wanted}\n{screen}");
    }
}

#[test]
fn a_value_is_changed_after_before_and_after_are_shown_and_a_yes() {
    let mut panel = editing();
    // The rows: name, baseurl, mirrorlist, enabled, gpgcheck.
    for _ in 0..3 {
        press(&mut panel, KeyCode::Down);
    }
    press(&mut panel, KeyCode::Backspace);
    typed(&mut panel, "0");
    press(&mut panel, KeyCode::Enter);
    let (changes, details) = asked(&panel);
    assert_eq!(changes.0, [("enabled".to_owned(), "0".to_owned())]);
    assert_eq!(details, ["enabled: 1 \u{2192} 0"]);
    assert!(sent(&mut panel).is_empty());
    press(&mut panel, KeyCode::Char('y'));
    assert!(matches!(
        sent(&mut panel).as_slice(),
        [Request::Apply(Act::Edit { .. })]
    ));
}

#[test]
fn a_new_address_shows_that_the_mirrors_are_commented_out() {
    let mut panel = editing();
    press(&mut panel, KeyCode::Down);
    typed(&mut panel, "https://e.org/r");
    press(&mut panel, KeyCode::Enter);
    let (changes, details) = asked(&panel);
    assert_eq!(
        changes.0,
        [
            ("baseurl".to_owned(), "https://e.org/r".to_owned()),
            ("mirrorlist".to_owned(), String::new())
        ]
    );
    assert!(details[1].ends_with("(commented out)"), "{details:?}");
}

#[test]
fn a_locked_key_takes_no_typing_and_mistakes_stay_in_the_form() {
    let mut panel = editing();
    for _ in 0..4 {
        press(&mut panel, KeyCode::Down);
    }
    typed(&mut panel, "0");
    press(&mut panel, KeyCode::Backspace);
    press(&mut panel, KeyCode::Enter);
    assert!(
        panel.editing.is_some() && panel.stage == Stage::Idle,
        "nothing changed"
    );

    let mut panel = editing();
    press(&mut panel, KeyCode::Down);
    typed(&mut panel, "http://e.org");
    press(&mut panel, KeyCode::Enter);
    assert!(panel.editing.is_some() && sent(&mut panel).is_empty());
    press(&mut panel, KeyCode::Esc);
    assert!(panel.editing.is_none());
}

#[test]
fn what_cannot_be_read_is_told_and_only_dnf_is_edited() {
    let mut panel = in_repos(FEDORA);
    press(&mut panel, KeyCode::Char('e'));
    assert!(sent(&mut panel).is_empty() && !panel.notice.as_ref().unwrap().1);

    panel.daemon.as_mut().unwrap().backend = "dnf".into();
    press(&mut panel, KeyCode::Char('e'));
    panel.apply(Box::new(Message::Section {
        id: "epel".into(),
        result: Err("in two files".into()),
    }));
    assert!(panel.editing.is_none() && panel.stage == Stage::Idle);
    assert!(panel.notice.as_ref().unwrap().0.contains("in two files"));
}
