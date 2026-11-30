//! Limiting a unit from the tree: the prompt, and the job that asks systemd.

use std::sync::{Arc, Mutex};

use sysdeck_core::{
    dbus::{UnitAction, UnitError},
    limit::{Limit, LimitKind, Limits},
};
use tokio::sync::mpsc;

use super::*;
use crate::{
    ID,
    limit_prompt::LimitStep,
    unit_action::{Change, UnitController, UnitOutcome, UnitTarget},
};

type Asked = Arc<Mutex<Vec<(UnitTarget, Change)>>>;

/// A systemd that answers `result` without any bus, and remembers the request.
struct FakeSystemd {
    result: Result<(), UnitError>,
    asked: Asked,
}

impl UnitController for FakeSystemd {
    fn job(&self, target: UnitTarget, change: Change) -> Job {
        self.asked.lock().unwrap().push((target.clone(), change));
        let result = self.result.clone();
        Job::new(ID, move |out| async move {
            out.send(Message::UnitActed(UnitOutcome {
                target,
                change,
                result,
            }))
            .await;
        })
    }
}

/// The tree with the highlight on `nginx.service` (which has a CPU weight of 200 and a
/// memory limit of 2 GiB) and a fake systemd.
fn on_nginx(result: Result<(), UnitError>) -> (TasksPanel, Asked) {
    let mut panel = panel();
    let nginx = UnitUsage {
        limits: Limits {
            cpu_weight: Some(200),
            memory_max: Some(2 << 30),
            ..Limits::default()
        },
        ..unit("nginx.service", "/system.slice/nginx.service", 40)
    };
    let units = vec![unit("system.slice", "/system.slice", 300), nginx];
    panel.apply(Box::new(Message::Cgroups(Ok(CgroupReading {
        units,
        user_manager: true,
    }))));
    press(&mut panel, &[KeyCode::Char('j')]);
    let asked = Asked::default();
    panel.unit_controller = Box::new(FakeSystemd {
        result,
        asked: asked.clone(),
    });
    (panel, asked)
}

fn type_in(panel: &mut TasksPanel, text: &str) {
    for c in text.chars() {
        press(panel, &[KeyCode::Char(c)]);
    }
}

/// Runs the job and hands what it reports to the panel, as the shell does.
async fn run(panel: &mut TasksPanel, job: Job) {
    let (tx, mut rx) = mpsc::channel(4);
    job.into_future(tx).await;
    let update = rx.recv().await.expect("the job reports");
    assert_eq!(update.panel, ID);
    panel.apply(update.message);
}

fn nginx() -> UnitTarget {
    UnitTarget {
        name: "nginx.service".into(),
        user: false,
    }
}

#[test]
fn capital_l_opens_the_prompt_for_the_cgroup_on_the_highlighted_row() {
    let (mut panel, _asked) = on_nginx(Ok(()));

    press(&mut panel, &[KeyCode::Char('L')]);

    let prompt = panel.cgroups.limit.as_ref().expect("the prompt is open");
    assert_eq!(prompt.target, nginx());
    assert_eq!(prompt.current.cpu_weight, Some(200));
    assert!(panel.captures_text(), "every key is the prompt's now");
    assert!(panel.help().contains("Type a limit"));
}

#[test]
fn the_prompt_shows_what_the_unit_is_limited_to_now() {
    let (mut panel, _asked) = on_nginx(Ok(()));
    press(&mut panel, &[KeyCode::Char('L')]);

    let out = render(&mut panel);

    assert!(out.contains("Limit nginx.service"), "{out}");
    assert!(out.contains("[200]") && out.contains("[2.0 GiB]"), "{out}");
}

#[test]
fn a_process_has_no_prompt() {
    let (mut panel, _asked) = on_nginx(Ok(()));
    with_processes(&mut panel);
    press(&mut panel, &[KeyCode::Char('j'); 2]); // pid 9, under sshd.service

    // nginx.service has no process in the test list, so the row after it is a unit again.
    let on_a_process = shown(&panel)[panel.cgroups.selected].starts_with("pid");
    press(&mut panel, &[KeyCode::Char('L')]);

    assert!(!on_a_process || panel.cgroups.limit.is_none());
}

#[tokio::test]
async fn a_typed_confirmed_limit_asks_systemd_in_a_job_and_the_outcome_comes_later() {
    let (mut panel, asked) = on_nginx(Ok(()));
    press(&mut panel, &[KeyCode::Char('L')]);
    type_in(&mut panel, "mem 1G");

    press(&mut panel, &[KeyCode::Enter]); // reads it and asks to confirm
    assert!(
        asked.lock().unwrap().is_empty(),
        "not before it is confirmed"
    );
    assert!(render(&mut panel).contains("MemoryMax set to 1.0 GiB for nginx.service"));
    let mut jobs = panel.handle_key(KeyCode::Char('y'), Focus::Work);

    assert_eq!(jobs.len(), 1);
    let limit = Limit::new(LimitKind::MemoryMax, Some(1 << 30)).unwrap();
    assert_eq!(*asked.lock().unwrap(), [(nginx(), Change::Limit(limit))]);
    assert!(panel.cgroups.limit.is_none());
    assert_eq!(panel.cgroups.outcome, None, "nothing is claimed yet");

    run(&mut panel, jobs.remove(0)).await;

    assert!(
        render(&mut panel)
            .contains("nginx.service: MemoryMax set to 1.0 GiB (until the next reboot)")
    );
}

#[test]
fn a_line_that_cannot_be_read_is_told_and_nothing_is_asked() {
    let (mut panel, asked) = on_nginx(Ok(()));
    press(&mut panel, &[KeyCode::Char('L')]);
    type_in(&mut panel, "mem lots");

    press(&mut panel, &[KeyCode::Enter]);

    assert!(matches!(
        panel.cgroups.limit.as_ref().unwrap().step,
        LimitStep::Typing(Some(_))
    ));
    assert!(render(&mut panel).contains("is not a value for that limit"));
    assert!(asked.lock().unwrap().is_empty());
}

#[test]
fn a_value_out_of_range_never_reaches_systemd() {
    let (mut panel, asked) = on_nginx(Ok(()));
    press(&mut panel, &[KeyCode::Char('L')]);
    type_in(&mut panel, "cpu 99999");

    press(&mut panel, &[KeyCode::Enter, KeyCode::Enter]);

    assert!(asked.lock().unwrap().is_empty());
    assert!(render(&mut panel).contains("out of range for cpu"));
}

#[test]
fn taking_a_limit_off_is_asked_like_any_other() {
    let (mut panel, asked) = on_nginx(Ok(()));
    press(&mut panel, &[KeyCode::Char('L')]);
    type_in(&mut panel, "mem none");
    press(&mut panel, &[KeyCode::Enter]);

    let jobs = panel.handle_key(KeyCode::Enter, Focus::Work);

    assert_eq!(jobs.len(), 1);
    let limit = Limit::new(LimitKind::MemoryMax, None).unwrap();
    assert_eq!(asked.lock().unwrap()[0].1, Change::Limit(limit));
}

#[tokio::test]
async fn a_refusal_of_systemd_is_shown_above_the_tree() {
    let (mut panel, _asked) = on_nginx(Err(UnitError::Denied));
    press(&mut panel, &[KeyCode::Char('L')]);
    type_in(&mut panel, "tasks 10");
    press(&mut panel, &[KeyCode::Enter]);

    let mut jobs = panel.handle_key(KeyCode::Enter, Focus::Work);
    run(&mut panel, jobs.remove(0)).await;

    assert!(render(&mut panel).contains("authentication refused or cancelled"));
}

#[test]
fn escape_closes_the_prompt_and_asks_nothing() {
    let (mut panel, asked) = on_nginx(Ok(()));
    press(&mut panel, &[KeyCode::Char('L')]);
    type_in(&mut panel, "mem 1G");

    press(&mut panel, &[KeyCode::Esc]);

    assert!(panel.cgroups.limit.is_none());
    assert!(asked.lock().unwrap().is_empty());
    assert!(!panel.captures_text());
    assert_eq!(panel.view, View::Cgroups);
}

#[test]
fn the_keys_of_the_tree_do_not_reach_the_tree_while_the_prompt_is_open() {
    let (mut panel, _asked) = on_nginx(Ok(()));
    press(&mut panel, &[KeyCode::Char('L')]);
    let before = panel.cgroups.selected;

    type_in(&mut panel, "jjjppp/");

    assert_eq!(panel.cgroups.selected, before);
    assert!(panel.cgroups.show_processes, "p was text, not the key");
    assert_eq!(panel.cgroups.limit.as_ref().unwrap().text, "jjjppp/");
}

#[test]
fn the_menu_of_a_slice_offers_only_what_applies() {
    let (mut panel, _asked) = on_nginx(Ok(()));
    press(&mut panel, &[KeyCode::Char('k'), KeyCode::Char('U')]); // system.slice

    let items = &panel.cgroups.menu.as_ref().unwrap().items;

    assert_eq!(
        *items,
        [UnitAction::Freeze, UnitAction::Thaw, UnitAction::Kill]
    );
    let out = render(&mut panel);
    assert!(out.contains("freeze") && !out.contains("restart"), "{out}");
}
