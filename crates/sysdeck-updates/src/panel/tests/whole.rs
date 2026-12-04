//! A system that takes only whole upgrades.

use crossterm::event::KeyCode;
use sysdeck_packagekit::Info;

use super::*;
use crate::{
    job::Request,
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
