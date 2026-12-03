use sysdeck_packagekit::Info;

use super::*;
use crate::testing::{finished, id, package, press, ready, sent, three, update};

const FEDORA: &str = "fedora;40;x86_64";
const NIXOS: &str = "nixos;26.05;x86_64";

fn names(panel: &UpdatesPanel) -> Vec<String> {
    panel
        .visible()
        .iter()
        .map(|u| u.id().name().to_owned())
        .collect()
}

fn confirming(panel: &mut UpdatesPanel) {
    press(panel, KeyCode::Char('u'));
    let ids = match sent(panel).as_slice() {
        [Request::Plan(ids)] => ids.clone(),
        other => panic!("a plan was expected: {other:?}"),
    };
    panel.apply(Box::new(Message::Plan {
        ids,
        result: Ok(vec![package(Info::Updating, "kernel")]),
    }));
}

#[tokio::test(flavor = "multi_thread")]
async fn opening_reads_once_through_the_job_and_the_answers_fill_the_panel() {
    let fake = Arc::new(crate::testing::Fake::new(three()));
    let mut panel = UpdatesPanel::with(fake);
    assert_eq!(panel.state, State::Idle);
    let mut jobs = panel.on_open();
    assert_eq!(jobs.len(), 1);
    assert!(panel.on_open().is_empty(), "the job is started once");
    assert_eq!(panel.state, State::Loading);

    // The job asks what the panel asked for, and its answers are what the panel is given.
    let (tx, mut told) = mpsc::channel(8);
    tokio::spawn(jobs.remove(0).into_future(tx));
    for _ in 0..2 {
        let update = tokio::time::timeout(std::time::Duration::from_secs(5), told.recv())
            .await
            .unwrap()
            .unwrap();
        panel.apply(update.message);
    }
    assert_eq!(panel.state, State::Ready);
    assert_eq!(names(&panel), ["kernel", "gtkhtml2", "powertop"]);
    assert!(panel.daemon.is_some());
}

#[test]
fn the_updates_come_most_urgent_first_and_the_cursor_stays_inside_them() {
    let mut panel = ready(FEDORA, three());
    assert_eq!(panel.state, State::Ready);
    assert_eq!(names(&panel), ["kernel", "gtkhtml2", "powertop"]);
    press(&mut panel, KeyCode::End);
    assert_eq!(panel.selected, 2);
    press(&mut panel, KeyCode::Char('j'));
    assert_eq!(panel.selected, 2, "it stops at the last one");
    // A shorter list than the cursor was on.
    panel.apply(Box::new(Message::Updates(Ok(vec![update(
        Info::Normal,
        "only",
    )]))));
    assert_eq!(panel.selected, 0);
    press(&mut panel, KeyCode::Char('k'));
    assert_eq!(panel.selected, 0);
}

#[test]
fn space_marks_and_moves_on_and_a_marks_everything_or_nothing() {
    let mut panel = ready(FEDORA, three());
    press(&mut panel, KeyCode::Char(' '));
    assert!(panel.marked.contains(&id("kernel")));
    assert_eq!(panel.selected, 1, "it moved to the next");
    press(&mut panel, KeyCode::Char('k'));
    press(&mut panel, KeyCode::Char(' '));
    assert!(panel.marked.is_empty(), "marking again unmarks");

    press(&mut panel, KeyCode::Char('a'));
    assert_eq!(panel.marked.len(), 3);
    press(&mut panel, KeyCode::Char('a'));
    assert!(panel.marked.is_empty(), "all marked: it clears them");
}

#[test]
fn only_the_security_updates_can_be_shown_and_a_cve_makes_one() {
    let mut panel = ready(FEDORA, three());
    press(&mut panel, KeyCode::Char('s'));
    assert!(panel.security_only);
    assert_eq!(names(&panel), ["kernel"]);
    press(&mut panel, KeyCode::Char('a'));
    assert_eq!(panel.marked.len(), 1, "what is not shown is not marked");
    press(&mut panel, KeyCode::Char('s'));
    assert_eq!(names(&panel).len(), 3);
}

#[test]
fn enter_opens_the_update_and_esc_closes_it_and_the_box_takes_the_keys() {
    let mut panel = ready(FEDORA, three());
    assert!(!panel.captures_text());
    press(&mut panel, KeyCode::Enter);
    assert_eq!(panel.detail.as_ref().map(|u| u.id().name()), Some("kernel"));
    assert!(panel.captures_text());
    // Keys do not move the list behind it, nor start an update.
    press(&mut panel, KeyCode::Char('j'));
    press(&mut panel, KeyCode::Char('u'));
    assert_eq!(panel.selected, 0);
    assert!(sent(&mut panel).is_empty());
    press(&mut panel, KeyCode::Esc);
    assert!(panel.detail.is_none());
    assert!(!panel.captures_text());
}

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
    assert!(panel.captures_text(), "the question takes every key");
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
    panel.apply(Box::new(Message::Progress(progress)));
    assert_eq!(panel.progress, None);
    confirming(&mut panel);
    press(&mut panel, KeyCode::Char('y'));
    panel.apply(Box::new(Message::Progress(progress)));
    assert_eq!(panel.progress, Some(progress));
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
fn what_was_updated_is_no_longer_marked_when_the_updates_are_read_again() {
    let mut panel = ready(FEDORA, three());
    press(&mut panel, KeyCode::Char('a'));
    panel.apply(Box::new(Message::Updates(Ok(vec![update(
        Info::Normal,
        "powertop",
    )]))));
    assert_eq!(panel.marked.len(), 1);
    assert!(panel.marked.contains(&id("powertop")));
}

#[test]
fn r_refreshes_the_lists_and_before_there_is_a_list_it_looks_again_at_packagekit() {
    let mut panel = ready(FEDORA, three());
    press(&mut panel, KeyCode::Char('r'));
    assert_eq!(sent(&mut panel), [Request::Refresh]);
    assert_eq!(panel.stage, Stage::Working(Work::Refresh));

    let mut gone = UpdatesPanel::with(std::sync::Arc::new(crate::testing::Fake::new(vec![])));
    gone.apply(Box::new(Message::Daemon(Err(Error::Unavailable))));
    assert_eq!(gone.state, State::Unavailable);
    press(&mut gone, KeyCode::Char('r'));
    assert_eq!(sent(&mut gone), [Request::Read]);
    assert_eq!(gone.state, State::Loading);
}

#[test]
fn a_failure_is_the_state_with_no_list_and_a_notice_with_one() {
    let mut empty = UpdatesPanel::with(std::sync::Arc::new(crate::testing::Fake::new(vec![])));
    empty.apply(Box::new(Message::Updates(Err(Error::Failed(
        "boom".into(),
    )))));
    assert_eq!(empty.state, State::Failed("boom".into()));

    let mut panel = ready(FEDORA, three());
    panel.apply(Box::new(Message::Updates(Err(Error::Failed(
        "boom".into(),
    )))));
    assert_eq!(panel.state, State::Ready, "the list stays");
    assert!(panel.notice.as_ref().unwrap().0.contains("boom"));
    assert_eq!(panel.updates.len(), 3);
}

#[test]
fn on_a_declarative_system_the_updates_are_listed_and_none_is_made() {
    let mut panel = ready(NIXOS, three());
    assert!(panel.declarative());
    for key in [KeyCode::Char('u'), KeyCode::Char('r')] {
        press(&mut panel, key);
        let (text, good) = panel.notice.clone().unwrap();
        assert!(!good && text.contains("NixOS"), "{text}");
    }
    assert!(sent(&mut panel).is_empty());
    assert_eq!(panel.stage, Stage::Idle);
    // Looking is still allowed.
    press(&mut panel, KeyCode::Enter);
    assert!(panel.detail.is_some());
}

#[test]
fn a_full_queue_says_the_panel_is_busy() {
    let mut panel = ready(FEDORA, three());
    for _ in 0..QUEUED {
        assert!(panel.send(Request::Cancel));
    }
    press(&mut panel, KeyCode::Char('u'));
    assert_eq!(
        panel.stage,
        Stage::Idle,
        "it did not start what it could not ask"
    );
    assert!(!panel.notice.as_ref().unwrap().1);
}

#[test]
fn keys_with_the_focus_on_the_sidebar_and_messages_of_others_are_ignored() {
    let mut panel = ready(FEDORA, three());
    assert!(
        panel
            .handle_key(KeyCode::Char('u'), Focus::Sidebar)
            .is_empty()
    );
    assert_eq!(panel.stage, Stage::Idle);
    panel.apply(Box::new(7_u8));
    assert_eq!(panel.updates.len(), 3);
}

#[test]
fn the_wheel_moves_three_at_a_time_and_the_help_lists_the_keys() {
    let mut panel = ready(
        FEDORA,
        (0..10)
            .map(|n| update(Info::Normal, &format!("p{n}")))
            .collect(),
    );
    let wheel = |kind| MouseEvent {
        kind,
        column: 0,
        row: 0,
        modifiers: crossterm::event::KeyModifiers::NONE,
    };
    panel.handle_mouse(wheel(MouseEventKind::ScrollDown));
    assert_eq!(panel.selected, 3);
    panel.handle_mouse(wheel(MouseEventKind::ScrollUp));
    assert_eq!(panel.selected, 0);

    let keys: Vec<String> = panel
        .shortcuts()
        .iter()
        .flat_map(|g| g.shortcuts.iter().map(|s| s.keys.to_string()))
        .collect();
    for wanted in ["Space", "u", "r", "s", "c"] {
        assert!(keys.iter().any(|k| k == wanted), "{wanted} in {keys:?}");
    }
}
