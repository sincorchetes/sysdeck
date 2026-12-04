//! Updates for the next start.

use crossterm::event::KeyCode;
use sysdeck_packagekit::{Exit, Finished, Info, Offline};
use sysdeck_panel::PanelView;

use super::*;
use crate::{
    job::{Message, Request, Work},
    testing::{package, press, ready, sent, three},
};

fn scheduled() -> UpdatesPanel {
    let mut panel = ready(FEDORA, three());
    panel.apply(Box::new(Message::Offline(Ok(Offline {
        prepared: 3,
        scheduled: true,
        last: None,
    }))));
    panel
}

#[test]
fn d_simulates_asks_and_downloads_for_the_next_start() {
    let mut panel = ready(FEDORA, three());
    press(&mut panel, KeyCode::Char('d'));
    let ids = match sent(&mut panel).as_slice() {
        [Request::Plan(ids)] => ids.clone(),
        other => panic!("a plan was expected: {other:?}"),
    };
    panel.apply(Box::new(Message::Plan {
        ids: ids.clone(),
        result: Ok(vec![package(Info::Updating, "kernel")]),
    }));
    assert!(matches!(&panel.stage, Stage::Confirming(c) if c.offline));
    press(&mut panel, KeyCode::Char('y'));
    assert_eq!(sent(&mut panel), [Request::Download(ids)]);
    panel.apply(Box::new(Message::Done {
        work: Work::Offline,
        result: Ok(Finished {
            exit: Exit::Success,
            error: None,
        }),
    }));
    assert!(panel.notice.as_ref().unwrap().1);
}

#[test]
fn x_takes_it_back_only_with_a_yes() {
    let mut panel = scheduled();
    press(&mut panel, KeyCode::Char('x'));
    assert!(panel.captures_text());
    press(&mut panel, KeyCode::Char('n'));
    assert!(sent(&mut panel).is_empty() && panel.stage == Stage::Idle);
    press(&mut panel, KeyCode::Char('x'));
    press(&mut panel, KeyCode::Char('y'));
    assert_eq!(sent(&mut panel), [Request::Unschedule]);

    let mut panel = ready(FEDORA, three());
    press(&mut panel, KeyCode::Char('x'));
    assert!(panel.stage == Stage::Idle && !panel.notice.as_ref().unwrap().1);
}

#[test]
fn a_declarative_system_schedules_nothing() {
    let mut panel = ready(NIXOS, three());
    press(&mut panel, KeyCode::Char('d'));
    assert!(sent(&mut panel).is_empty());
}
