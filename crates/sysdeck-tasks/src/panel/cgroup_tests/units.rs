//! Acting on a unit from the tree: the menu, and the job that asks systemd.

use std::sync::{Arc, Mutex};

use sysdeck_core::dbus::{UnitAction, UnitError};
use tokio::sync::mpsc;

use super::*;
use crate::{
    ID,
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

/// The tree with the highlight on `system.slice` (the first row) and a fake systemd.
fn with_systemd(result: Result<(), UnitError>) -> (TasksPanel, Asked) {
    let mut panel = panel();
    let asked = Asked::default();
    panel.unit_controller = Box::new(FakeSystemd {
        result,
        asked: asked.clone(),
    });
    (panel, asked)
}

fn target(name: &str) -> UnitTarget {
    UnitTarget {
        name: name.into(),
        user: false,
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

/// Opens the menu on the `nginx.service` row and presses `codes` after it.
fn on_nginx(panel: &mut TasksPanel, codes: &[KeyCode]) -> Vec<Job> {
    let mut jobs = panel.handle_key(KeyCode::Char('j'), Focus::Work);
    jobs.extend(panel.handle_key(KeyCode::Char('U'), Focus::Work));
    for code in codes {
        jobs = panel.handle_key(*code, Focus::Work);
    }
    jobs
}

#[test]
fn capital_u_opens_the_menu_for_the_cgroup_on_the_highlighted_row() {
    let (mut panel, _asked) = with_systemd(Ok(()));

    on_nginx(&mut panel, &[]);

    let menu = panel.cgroups.menu.as_ref().expect("the menu is open");
    assert_eq!(menu.target, target("nginx.service"));
    assert!(panel.captures_text(), "the back keys are the menu's now");
    assert!(panel.help().contains("Enter: choose"));
    assert!(render(&mut panel).contains("Act on nginx.service"));
}

#[test]
fn a_unit_of_the_users_systemd_is_asked_of_that_systemd() {
    let (mut panel, _asked) = with_systemd(Ok(()));
    let units = vec![UnitUsage {
        user: true,
        ..unit("app.slice", "/user.slice/app.slice", 1)
    }];
    panel.apply(Box::new(Message::Cgroups(Ok(CgroupReading {
        units,
        user_manager: true,
    }))));

    press(&mut panel, &[KeyCode::Char('U')]);

    let menu = panel.cgroups.menu.as_ref().unwrap();
    assert_eq!(
        menu.target,
        UnitTarget {
            name: "app.slice".into(),
            user: true
        }
    );
}

#[test]
fn a_process_has_no_unit_menu() {
    let (mut panel, _asked) = with_systemd(Ok(()));
    with_processes(&mut panel);
    press(&mut panel, &[KeyCode::Char('j'); 3]); // pid 9

    press(&mut panel, &[KeyCode::Char('U')]);

    assert!(panel.cgroups.menu.is_none());
}

#[tokio::test]
async fn confirming_an_action_asks_systemd_in_a_job_and_the_outcome_comes_later() {
    let (mut panel, asked) = with_systemd(Ok(()));

    // Restart is the first action; it interrupts something, so it is confirmed.
    let mut jobs = on_nginx(&mut panel, &[KeyCode::Enter, KeyCode::Char('y')]);

    assert_eq!(jobs.len(), 1);
    assert_eq!(
        *asked.lock().unwrap(),
        [(target("nginx.service"), Change::Action(UnitAction::Restart))]
    );
    assert!(panel.cgroups.menu.is_none());
    assert_eq!(panel.cgroups.outcome, None, "nothing is claimed yet");

    run(&mut panel, jobs.remove(0)).await;

    assert!(render(&mut panel).contains("nginx.service: restart requested"));
}

#[test]
fn an_action_that_interrupts_nothing_goes_at_once_and_one_that_does_asks_first() {
    let (mut panel, asked) = with_systemd(Ok(()));

    // Reload is the second action and needs no confirmation.
    let jobs = on_nginx(&mut panel, &[KeyCode::Down, KeyCode::Enter]);
    assert_eq!(jobs.len(), 1);
    assert_eq!(
        asked.lock().unwrap()[0].1,
        Change::Action(UnitAction::Reload)
    );

    // Stop is the third and asks first.
    let jobs = on_nginx_again(&mut panel);
    assert!(jobs.is_empty(), "stop asks first");
    assert!(render(&mut panel).contains("Stop nginx.service?"));
    assert_eq!(asked.lock().unwrap().len(), 1);
}

/// The menu again on the highlighted row, on `Stop`, chosen.
fn on_nginx_again(panel: &mut TasksPanel) -> Vec<Job> {
    let mut jobs = vec![];
    for code in [
        KeyCode::Char('U'),
        KeyCode::Down,
        KeyCode::Down,
        KeyCode::Enter,
    ] {
        jobs = panel.handle_key(code, Focus::Work);
    }
    jobs
}

#[tokio::test]
async fn a_refusal_of_systemd_is_shown_above_the_tree() {
    let (mut panel, _asked) = with_systemd(Err(UnitError::Denied));

    let mut jobs = on_nginx(&mut panel, &[KeyCode::Enter, KeyCode::Char('y')]);
    run(&mut panel, jobs.remove(0)).await;

    assert!(render(&mut panel).contains("authentication refused or cancelled"));
}

#[test]
fn the_back_keys_close_the_menu_and_ask_nothing() {
    let (mut panel, asked) = with_systemd(Ok(()));

    on_nginx(&mut panel, &[KeyCode::Esc]);

    assert!(panel.cgroups.menu.is_none());
    assert!(asked.lock().unwrap().is_empty());
    assert_eq!(panel.view, View::Cgroups);
}

#[test]
fn what_came_of_an_action_goes_away_with_the_next_key() {
    let (mut panel, _asked) = with_systemd(Ok(()));
    panel.apply(Box::new(Message::UnitActed(UnitOutcome {
        target: target("nginx.service"),
        change: Change::Action(UnitAction::Stop),
        result: Ok(()),
    })));
    assert!(panel.cgroups.outcome.is_some());

    press(&mut panel, &[KeyCode::Char('j')]);

    assert!(panel.cgroups.outcome.is_none());
}
