//! A system that takes only whole upgrades.

use crossterm::event::KeyCode;
use sysdeck_packagekit::{Info, Package, PackageId};
use sysdeck_panel::PanelView;

use super::*;
use crate::{
    job::{Message, Request},
    testing::{press, ready, sent, three, update},
};

fn arch() -> UpdatesPanel {
    let mut updates = three();
    updates.push(update(Info::Blocked, "held"));
    let mut panel = ready("arch;rolling;x86_64", updates);
    panel.daemon.as_mut().unwrap().backend = "alpm".into();
    panel
}

#[test]
fn u_and_d_take_everything_but_what_is_held_back() {
    for key in ['u', 'd'] {
        let mut panel = arch();
        press(&mut panel, KeyCode::Char(key));
        match sent(&mut panel).as_slice() {
            [Request::Plan(ids)] => assert_eq!(ids.len(), 3),
            other => panic!("a plan was expected: {other:?}"),
        }
    }
}

#[test]
fn nothing_is_marked() {
    for key in [' ', 'a'] {
        let mut panel = arch();
        press(&mut panel, KeyCode::Char(key));
        assert!(panel.marked.is_empty() && !panel.notice.as_ref().unwrap().1);
    }
}

#[test]
fn an_upgrade_with_optimized_builds_is_a_command_for_the_user() {
    let mut panel = arch();
    let id = PackageId::parse("gimp;3;x86_64_v4;extra-v4").unwrap();
    press(&mut panel, KeyCode::Char('d'));
    let ids = match sent(&mut panel).as_slice() {
        [Request::Plan(ids)] => ids.clone(),
        other => panic!("a plan was expected: {other:?}"),
    };
    panel.apply(Box::new(Message::Plan {
        ids,
        result: Ok(vec![Package {
            info: Info::Updating,
            id,
            summary: String::new(),
        }]),
    }));
    assert_eq!(panel.stage, Stage::ByHand);
    press(&mut panel, KeyCode::Char('y'));
    assert_eq!(panel.take_command().as_deref(), Some("sudo pacman -Syu"));
    assert!(sent(&mut panel).is_empty());
}
