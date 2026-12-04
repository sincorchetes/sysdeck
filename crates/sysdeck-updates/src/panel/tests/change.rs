//! Asking for a change, confirming it, following it and how it ended.

use crossterm::event::KeyCode;
use sysdeck_packagekit::{Error, Event, Exit, Finished, Info, Progress};
use sysdeck_panel::PanelView;

use super::*;

#[test]
fn u_asks_for_a_plan_of_what_is_marked_or_of_the_one_under_the_cursor() {
    let mut panel = ready(FEDORA, three());
    press(&mut panel, KeyCode::Char('u'));
    assert_eq!(sent(&mut panel), [Request::Plan(vec![id("kernel")])]);
    assert!(matches!(panel.stage, Stage::Planning(_)));
    assert!(panel.stage != Stage::Idle);

    let mut panel = ready(FEDORA, three());
    press(&mut panel, KeyCode::Char('a'));
    press(&mut panel, KeyCode::Char('u'));
    // In the order of the list, which is the most urgent first.
    assert_eq!(
        sent(&mut panel),
        [Request::Plan(vec![
            id("kernel"),
            id("gtkhtml2"),
            id("powertop")
        ])]
    );
}

#[test]
fn nothing_is_asked_when_there_is_nothing_to_update() {
    let mut panel = ready(FEDORA, vec![]);
    press(&mut panel, KeyCode::Char('u'));
    assert!(sent(&mut panel).is_empty());
    assert_eq!(panel.stage, Stage::Idle);
}

#[test]
fn the_plan_is_shown_with_what_it_would_do_and_the_restart_of_what_is_updated() {
    let mut panel = ready(FEDORA, three());
    press(&mut panel, KeyCode::Char('u'));
    let ids = vec![id("kernel")];
    let _ = sent(&mut panel);
    panel.apply(Box::new(Message::Plan {
        ids: ids.clone(),
        result: Ok(vec![
            package(Info::Updating, "kernel"),
            package(Info::Installing, "libnew"),
            package(Info::Removing, "oldlib"),
        ]),
    }));
    let Stage::Confirming(confirm) = &panel.stage else {
        panic!("the question was expected: {:?}", panel.stage);
    };
    assert_eq!(confirm.ids, ids);
    assert_eq!((confirm.plan.updating, confirm.plan.installing), (1, 1));
    assert_eq!(confirm.plan.removing, ["oldlib"]);
    assert_eq!(confirm.restart, Restart::System);
    assert!(!confirm.restart_unknown);
    assert!(panel.captures_text(), "the question takes every key");
}

#[test]
fn a_restart_not_known_yet_is_not_taken_as_none() {
    let mut panel = ready(FEDORA, vec![update(Info::Normal, "kernel")]);
    confirming(&mut panel);
    assert!(matches!(&panel.stage, Stage::Confirming(c) if c.restart_unknown));
    press(&mut panel, KeyCode::Char('y'));
    panel.apply(Box::new(Message::Done {
        work: Work::Update,
        result: Ok(Finished {
            exit: Exit::Success,
            error: None,
        }),
    }));
    let (text, good) = panel.notice.clone().unwrap();
    assert!(good && text.contains("may be needed"), "{text}");
}

#[test]
fn a_plan_for_something_that_is_no_longer_asked_is_dropped() {
    let mut panel = ready(FEDORA, three());
    press(&mut panel, KeyCode::Char('u'));
    panel.apply(Box::new(Message::Plan {
        ids: vec![id("other")],
        result: Ok(vec![]),
    }));
    assert!(matches!(panel.stage, Stage::Planning(_)));
    // And one that arrives when nothing was asked.
    let mut idle = ready(FEDORA, three());
    idle.apply(Box::new(Message::Plan {
        ids: vec![id("kernel")],
        result: Ok(vec![]),
    }));
    assert_eq!(idle.stage, Stage::Idle);
}

#[test]
fn a_plan_that_failed_says_why_and_goes_back_to_idle() {
    let mut panel = ready(FEDORA, three());
    press(&mut panel, KeyCode::Char('u'));
    panel.apply(Box::new(Message::Plan {
        ids: vec![id("kernel")],
        result: Err(Error::Failed("repository unreachable".into())),
    }));
    assert_eq!(panel.stage, Stage::Idle);
    let (text, good) = panel.notice.clone().unwrap();
    assert!(text.contains("repository unreachable") && !good);
}

#[test]
fn only_a_yes_makes_the_change_and_any_other_key_cancels_it() {
    let mut panel = ready(FEDORA, three());
    confirming(&mut panel);
    press(&mut panel, KeyCode::Char('n'));
    assert_eq!(panel.stage, Stage::Idle);
    assert!(sent(&mut panel).is_empty(), "no was not a yes");

    confirming(&mut panel);
    press(&mut panel, KeyCode::Enter);
    assert!(sent(&mut panel).is_empty(), "Enter is not a yes");

    confirming(&mut panel);
    press(&mut panel, KeyCode::Char('y'));
    assert_eq!(sent(&mut panel), [Request::Apply(vec![id("kernel")])]);
    assert_eq!(panel.stage, Stage::Working(Work::Update));
}

#[test]
fn while_something_is_done_only_c_is_heard_and_it_asks_to_stop() {
    let mut panel = ready(FEDORA, three());
    confirming(&mut panel);
    press(&mut panel, KeyCode::Char('y'));
    let _ = sent(&mut panel);
    for key in [
        KeyCode::Char('u'),
        KeyCode::Char('r'),
        KeyCode::Char('j'),
        KeyCode::Enter,
    ] {
        press(&mut panel, key);
    }
    assert!(sent(&mut panel).is_empty());
    assert!(panel.detail.is_none());
    press(&mut panel, KeyCode::Char('c'));
    assert_eq!(sent(&mut panel), [Request::Cancel]);
}

#[test]
fn progress_is_kept_only_while_something_is_done() {
    let mut panel = ready(FEDORA, three());
    let progress = Progress {
        status: sysdeck_packagekit::Status::Downloading,
        percent: Some(40),
    };
    panel.apply(Box::new(Message::Event(Event::Progress(progress))));
    assert_eq!(panel.activity, None);
    confirming(&mut panel);
    press(&mut panel, KeyCode::Char('y'));
    panel.apply(Box::new(Message::Event(Event::Progress(progress))));
    let activity = panel.activity.clone().unwrap();
    assert!(!activity.is_finished());
}

#[test]
fn the_end_of_a_change_says_how_it_went_and_the_restart_it_asks_for() {
    let mut panel = ready(FEDORA, three());
    confirming(&mut panel);
    press(&mut panel, KeyCode::Char('y'));
    panel.apply(Box::new(Message::Done {
        work: Work::Update,
        result: Ok(Finished {
            exit: Exit::Success,
            error: None,
        }),
    }));
    assert_eq!(panel.stage, Stage::Idle);
    let (text, good) = panel.notice.clone().unwrap();
    assert!(good && text.contains("restarted"), "{text}");

    for (exit, error, wanted) in [
        (Exit::Cancelled, None, "Cancelled"),
        (Exit::Failed, Some("no space left"), "no space left"),
        (Exit::NeedsSomethingElse, Some("a key"), "cannot be given"),
    ] {
        panel.apply(Box::new(Message::Done {
            work: Work::Update,
            result: Ok(Finished {
                exit,
                error: error.map(str::to_owned),
            }),
        }));
        let (text, good) = panel.notice.clone().unwrap();
        assert!(!good && text.contains(wanted), "{text}");
    }
    panel.apply(Box::new(Message::Done {
        work: Work::Update,
        result: Err(Error::Unavailable),
    }));
    assert!(!panel.notice.as_ref().unwrap().1);
    let _ = finished(Exit::Success, None);
}

#[test]
fn what_was_done_stays_until_it_is_closed_and_takes_every_key_meanwhile() {
    let mut panel = ready(FEDORA, three());
    confirming(&mut panel);
    press(&mut panel, KeyCode::Char('y'));
    let _ = sent(&mut panel);
    assert!(!panel.captures_text(), "while it runs the focus can leave");
    panel.apply(Box::new(Message::Done {
        work: Work::Update,
        result: Ok(Finished {
            exit: Exit::Success,
            error: None,
        }),
    }));
    assert!(panel.captures_text());
    press(&mut panel, KeyCode::Char('u'));
    assert!(sent(&mut panel).is_empty() && panel.activity.is_some());
    press(&mut panel, KeyCode::Esc);
    assert!(panel.activity.is_none() && !panel.captures_text());
}
