//! The repositories: what can be asked of them.

use crossterm::event::KeyCode;
use sysdeck_packagekit::{Exit, Finished};
use sysdeck_panel::PanelView;

use super::*;
use crate::testing::{daemon, in_repos, press, ready, sent};
use crate::{act::Act, job::Request};

#[test]
fn the_repositories_come_by_name_and_take_the_keys() {
    let mut panel = in_repos(FEDORA);
    assert!(panel.captures_text());
    let ids: Vec<&str> = panel
        .repos
        .as_ref()
        .unwrap()
        .all()
        .iter()
        .map(|r| r.id.as_str())
        .collect();
    assert_eq!(ids, ["epel", "updates"]);
    press(&mut panel, KeyCode::Esc);
    assert!(panel.repos.is_none() && !panel.captures_text());
}

#[test]
fn enabling_asks_for_a_yes_without_a_simulation_and_then_reads_again() {
    let mut panel = in_repos(FEDORA);
    press(&mut panel, KeyCode::Char(' '));
    let enable = Act::Enable {
        repo: "epel".into(),
        enabled: true,
    };
    assert_eq!(panel.stage, Stage::Confirming(enable.clone(), None));
    assert!(sent(&mut panel).is_empty());
    press(&mut panel, KeyCode::Char('y'));
    assert_eq!(sent(&mut panel), [Request::Apply(enable)]);
    panel.apply(Box::new(Message::Done(Ok(Finished {
        exit: Exit::Failed,
        error: Some("not allowed".into()),
    }))));
    assert_eq!(sent(&mut panel), [Request::Repos], "even when it failed");
}

#[test]
fn removing_a_repository_is_simulated_first() {
    let mut panel = in_repos(FEDORA);
    press(&mut panel, KeyCode::Char('j'));
    press(&mut panel, KeyCode::Char('x'));
    let remove = Act::RemoveRepo("updates".into());
    assert_eq!(sent(&mut panel), [Request::Plan(remove)]);
}

#[test]
fn what_the_package_manager_cannot_do_is_not_asked() {
    let mut panel = in_repos(FEDORA);
    panel.daemon.as_mut().unwrap().roles = 0;
    for key in [KeyCode::Char(' '), KeyCode::Char('x')] {
        press(&mut panel, key);
        assert!(sent(&mut panel).is_empty() && panel.stage == Stage::Idle);
        assert!(!panel.notice.as_ref().unwrap().1);
    }
    let mut none = ready(FEDORA);
    none.daemon = Some(sysdeck_packagekit::Daemon {
        roles: 0,
        ..daemon(FEDORA)
    });
    press(&mut none, KeyCode::Char('R'));
    assert!(none.repos.is_none() && sent(&mut none).is_empty());
}

#[test]
fn on_a_declarative_system_the_repositories_are_only_looked_at() {
    let mut panel = in_repos("nixos;26.05;x86_64");
    press(&mut panel, KeyCode::Char(' '));
    assert_eq!(panel.stage, Stage::Idle);
    assert!(panel.notice.as_ref().unwrap().0.contains("NixOS"));
}

#[test]
fn what_went_well_is_shown_at_once_without_asking_again() {
    let mut panel = in_repos(FEDORA);
    press(&mut panel, KeyCode::Char(' '));
    press(&mut panel, KeyCode::Char('y'));
    let _ = sent(&mut panel);
    panel.apply(Box::new(Message::Done(Ok(Finished {
        exit: Exit::Success,
        error: None,
    }))));
    assert!(
        sent(&mut panel).is_empty(),
        "the old state is not read back"
    );
    let repos = panel.repos.as_ref().unwrap();
    assert!(repos.all().iter().all(|r| r.enabled), "epel is enabled now");

    panel.show_made(&Act::RemoveRepo("epel".into()));
    panel.show_made(&Act::RemoveAdded("none".into()));
    let ids: Vec<&str> = panel
        .repos
        .as_ref()
        .unwrap()
        .all()
        .iter()
        .map(|r| r.id.as_str())
        .collect();
    assert_eq!(ids, ["updates"]);
}

#[test]
fn with_pacman_lists_are_not_refreshed_and_repositories_are_edited_by_the_user() {
    let mut panel = in_repos(FEDORA);
    panel.daemon.as_mut().unwrap().backend = "alpm".into();
    for key in [' ', 'x', 'n'] {
        press(&mut panel, KeyCode::Char(key));
        assert!(
            panel.stage == Stage::Idle && panel.adding.is_none(),
            "{key}"
        );
    }
    press(&mut panel, KeyCode::Char('e'));
    press(&mut panel, KeyCode::Char('y'));
    assert_eq!(
        panel.take_command().as_deref(),
        Some("sudoedit /etc/pacman.conf")
    );
    assert!(sent(&mut panel).is_empty());
    press(&mut panel, KeyCode::Esc);
    press(&mut panel, KeyCode::Char('r'));
    assert!(!sent(&mut panel).contains(&Request::Apply(Act::Refresh)));
}
