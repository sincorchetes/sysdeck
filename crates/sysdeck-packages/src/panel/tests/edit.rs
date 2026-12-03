//! Editing a repository that is there.

use crossterm::event::KeyCode;
use sysdeck_core::repository::edit::{Changes, Fields};
use sysdeck_panel::PanelView;

use super::*;
use crate::{
    act::Act,
    job::Request,
    testing::{in_repos, press, sent},
};

/// The form of `epel`, which takes its address from mirrors, open.
fn editing() -> PackagesPanel {
    let mut panel = in_repos(FEDORA);
    panel.daemon.as_mut().unwrap().backend = "dnf".into();
    press(&mut panel, KeyCode::Char('e'));
    assert_eq!(sent(&mut panel), [Request::Fields("epel".into())]);
    panel.apply(Box::new(Message::Fields {
        id: "epel".into(),
        result: Ok(Fields {
            name: "EPEL".into(),
            baseurl: String::new(),
            mirrored: true,
            signed_metadata: false,
        }),
    }));
    assert!(panel.editing.is_some() && panel.captures_text());
    panel
}

#[test]
fn only_what_changed_is_sent_after_before_and_after_are_shown_and_a_yes() {
    let mut panel = editing();
    press(&mut panel, KeyCode::Down);
    "https://e.org/r"
        .chars()
        .for_each(|c| press(&mut panel, KeyCode::Char(c)));
    press(&mut panel, KeyCode::Enter);
    let Stage::Confirming(act, None) = panel.stage.clone() else {
        panic!("the question was expected: {:?}", panel.stage);
    };
    let Act::Edit {
        repo,
        changes,
        details,
    } = &act
    else {
        panic!("an edit was expected: {act:?}");
    };
    assert_eq!(repo, "epel");
    assert_eq!(
        *changes,
        Changes {
            baseurl: Some("https://e.org/r".into()),
            ..Changes::default()
        }
    );
    assert!(
        details[0].contains("\u{2192} https://e.org/r"),
        "{details:?}"
    );
    assert!(details[1].contains("commented out"), "{details:?}");
    assert!(sent(&mut panel).is_empty());
    press(&mut panel, KeyCode::Char('y'));
    assert_eq!(sent(&mut panel), [Request::Apply(act)]);
}

#[test]
fn nothing_changed_and_a_bad_address_stay_in_the_form() {
    let mut panel = editing();
    press(&mut panel, KeyCode::Enter);
    assert!(panel.editing.is_some() && panel.stage == Stage::Idle);
    press(&mut panel, KeyCode::Down);
    "http://e.org"
        .chars()
        .for_each(|c| press(&mut panel, KeyCode::Char(c)));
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
    panel.apply(Box::new(Message::Fields {
        id: "epel".into(),
        result: Err("in two files".into()),
    }));
    assert!(panel.editing.is_none() && panel.stage == Stage::Idle);
    assert!(panel.notice.as_ref().unwrap().0.contains("in two files"));
}
