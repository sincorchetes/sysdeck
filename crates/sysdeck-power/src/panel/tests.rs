use super::*;
use crate::{
    model::{Profile, Snapshot},
    power::Failure,
};

fn snapshot(active: &str) -> Snapshot {
    Snapshot {
        profiles: ["power-saver", "balanced", "performance"]
            .iter()
            .map(|n| Profile {
                name: (*n).into(),
                driver: "d".into(),
            })
            .collect(),
        active: active.into(),
        degraded: None,
        holds: vec![],
        battery_aware: None,
        supply: None,
        system: None,
        scheduler: None,
    }
}

fn ready(active: &str) -> PowerPanel {
    let mut panel = PowerPanel::new();
    panel.apply(Box::new(Message::Snapshot(Ok(snapshot(active)))));
    panel
}

fn press(panel: &mut PowerPanel, code: KeyCode) {
    assert!(panel.handle_key(code, Focus::Work).is_empty());
}

fn sent(panel: &mut PowerPanel) -> Vec<Command> {
    std::iter::from_fn(|| panel.waiting.as_mut()?.try_recv().ok()).collect()
}

fn names(panel: &PowerPanel) -> Vec<String> {
    panel.profiles().iter().map(|p| p.name.clone()).collect()
}

#[test]
fn the_profiles_are_shown_with_the_most_power_first_and_the_cursor_starts_on_the_one_in_use() {
    let panel = ready("balanced");
    assert_eq!(names(&panel), ["performance", "balanced", "power-saver"]);
    assert_eq!(panel.cursor(), 1);
}

#[test]
fn the_cursor_moves_and_stops_at_both_ends() {
    let mut panel = ready("balanced");
    press(&mut panel, KeyCode::Char('j'));
    press(&mut panel, KeyCode::Char('j'));
    assert_eq!(panel.cursor(), 2);
    press(&mut panel, KeyCode::Home);
    assert_eq!(panel.cursor(), 0);
    press(&mut panel, KeyCode::Up);
    assert_eq!(panel.cursor(), 0);
    press(&mut panel, KeyCode::End);
    assert_eq!(panel.cursor(), 2);
}

#[test]
fn enter_uses_the_profile_under_the_cursor_and_does_nothing_on_the_one_in_use() {
    let mut panel = ready("balanced");
    press(&mut panel, KeyCode::Enter);
    assert!(sent(&mut panel).is_empty());
    press(&mut panel, KeyCode::Up);
    press(&mut panel, KeyCode::Enter);
    assert_eq!(sent(&mut panel), [Command::Set("performance".into())]);
    assert_eq!(panel.pending, 1);
}

#[test]
fn r_asks_to_read_again_and_an_answer_clears_what_is_pending() {
    let mut panel = ready("balanced");
    press(&mut panel, KeyCode::Char('r'));
    assert_eq!(sent(&mut panel), [Command::Refresh]);
    panel.apply(Box::new(Message::Done(Ok(()))));
    assert_eq!(panel.pending, 0);
    assert!(panel.notice.is_none());
}

#[test]
fn a_refusal_is_shown_and_goes_with_the_next_key() {
    let mut panel = ready("balanced");
    press(&mut panel, KeyCode::Up);
    press(&mut panel, KeyCode::Enter);
    panel.apply(Box::new(Message::Done(Err("not allowed".into()))));
    assert_eq!(
        panel.notice.as_deref(),
        Some("The profile could not be changed: not allowed")
    );
    press(&mut panel, KeyCode::Char('j'));
    assert!(panel.notice.is_none());
}

#[test]
fn a_full_queue_says_so_instead_of_waiting() {
    let mut panel = ready("balanced");
    for _ in 0..=QUEUED_COMMANDS {
        press(&mut panel, KeyCode::Char('r'));
    }
    assert_eq!(
        panel.notice.as_deref(),
        Some("Something is still being done")
    );
}

#[test]
fn a_click_on_a_profile_uses_it_and_a_click_elsewhere_does_nothing() {
    let mut panel = ready("balanced");
    panel.columns = (2, 62);
    panel.hits = vec![
        (5, Row::Daemon("performance".into())),
        (6, Row::Daemon("balanced".into())),
    ];
    let click = |row: u16| MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: 4,
        row,
        modifiers: crossterm::event::KeyModifiers::NONE,
    };
    panel.handle_mouse(click(5));
    assert_eq!(sent(&mut panel), [Command::Set("performance".into())]);
    panel.handle_mouse(click(30));
    panel.handle_mouse(click(6));
    assert!(sent(&mut panel).is_empty(), "outside, and the one in use");
}

#[test]
fn the_wheel_moves_the_cursor() {
    let mut panel = ready("balanced");
    let wheel = |kind| MouseEvent {
        kind,
        column: 1,
        row: 1,
        modifiers: crossterm::event::KeyModifiers::NONE,
    };
    panel.handle_mouse(wheel(MouseEventKind::ScrollUp));
    assert_eq!(panel.cursor(), 0);
}

#[test]
fn keys_from_the_module_list_and_messages_that_are_not_ours_do_nothing() {
    let mut panel = ready("balanced");
    assert!(panel.handle_key(KeyCode::Enter, Focus::Sidebar).is_empty());
    panel.apply(Box::new(5_u8));
    assert!(sent(&mut panel).is_empty());
}

#[test]
fn the_bus_is_only_talked_to_once_the_panel_is_opened_and_one_job_starts() {
    let mut panel = PowerPanel::new();
    assert!(matches!(panel.status, Load::Idle));
    assert_eq!(panel.on_open().len(), 1);
    assert!(matches!(panel.status, Load::Loading));
    assert!(panel.on_open().is_empty());
}

#[test]
fn a_failed_reading_is_kept_and_a_later_good_one_replaces_it() {
    let mut panel = PowerPanel::new();
    panel.apply(Box::new(Message::Snapshot(Err(Failure::Unavailable))));
    assert!(matches!(panel.status, Load::Failed(Failure::Unavailable)));
    panel.apply(Box::new(Message::Snapshot(Ok(snapshot("balanced")))));
    assert!(panel.snapshot().is_some());
}

#[test]
fn the_cursor_stays_on_its_profile_when_the_list_changes() {
    let mut panel = ready("balanced");
    press(&mut panel, KeyCode::Down);
    let mut fewer = snapshot("balanced");
    fewer.profiles.retain(|p| p.name != "performance");
    panel.apply(Box::new(Message::Snapshot(Ok(fewer))));
    assert_eq!(names(&panel)[panel.cursor()], "power-saver");
}

#[test]
fn the_keys_are_in_the_help() {
    let keys: Vec<String> = panel_keys();
    for wanted in ["j/k", "Enter/Space/l", "r"] {
        assert!(keys.iter().any(|k| k == wanted), "{wanted}");
    }
}

fn panel_keys() -> Vec<String> {
    PowerPanel::new()
        .shortcuts()
        .iter()
        .flat_map(|g| g.shortcuts.iter().map(|s| s.keys.to_string()))
        .collect()
}

fn with_system(active: Option<SystemProfile>, on_battery: bool) -> PowerPanel {
    let mut panel = PowerPanel::new();
    let mut snapshot = snapshot("balanced");
    snapshot.system = Some(crate::model::System {
        machine: crate::model::Machine::Laptop,
        governor: None,
        on_battery,
        active,
        profiles: SystemProfile::ALL
            .iter()
            .map(|p| {
                let why = (on_battery && *p == SystemProfile::FullPerformance)
                    .then_some(Refusal::NeedsMains);
                (*p, why)
            })
            .collect(),
        savings: vec![],
        charge: None,
    });
    panel.apply(Box::new(Message::Snapshot(Ok(snapshot))));
    panel
}

#[test]
fn the_system_profiles_follow_the_ones_of_the_daemon_in_one_list() {
    let panel = with_system(None, false);
    let rows = panel.rows();
    assert_eq!(rows.len(), 3 + 4);
    assert_eq!(rows[3], Row::System(SystemProfile::FullPerformance));
    assert_eq!(rows[6], Row::System(SystemProfile::PowerSave));
}

#[test]
fn enter_on_a_system_profile_asks_sysdeck_powerd_and_does_nothing_on_the_one_in_use() {
    let mut panel = with_system(Some(SystemProfile::Balanced), false);
    press(&mut panel, KeyCode::End);
    press(&mut panel, KeyCode::Enter);
    assert_eq!(
        sent(&mut panel),
        [Command::ApplySystem(SystemProfile::PowerSave)]
    );
    press(&mut panel, KeyCode::Up);
    press(&mut panel, KeyCode::Enter);
    assert!(sent(&mut panel).is_empty(), "balanced is in use");
}

#[test]
fn full_performance_on_a_laptop_on_battery_is_refused_here_with_the_reason() {
    let mut panel = with_system(None, true);
    for _ in 0..2 {
        press(&mut panel, KeyCode::Down);
    }
    press(&mut panel, KeyCode::Enter);
    assert!(sent(&mut panel).is_empty());
    assert!(panel.notice.as_deref().unwrap().contains("mains"));
}

#[test]
fn a_click_on_a_system_row_applies_it() {
    let mut panel = with_system(None, false);
    panel.columns = (0, 100);
    panel.hits = vec![(9, Row::System(SystemProfile::Performance))];
    panel.handle_mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: 3,
        row: 9,
        modifiers: crossterm::event::KeyModifiers::NONE,
    });
    assert_eq!(
        sent(&mut panel),
        [Command::ApplySystem(SystemProfile::Performance)]
    );
}

fn with_scheduler(unit: Option<&str>) -> PowerPanel {
    let mut panel = PowerPanel::new();
    let mut snapshot = snapshot("balanced");
    snapshot.scheduler = Some(crate::model::Scheduler {
        name: "lavd_1.1.4".into(),
        running: true,
        switch_all: Some(true),
        rejected: Some(0),
        args: Some("--autopower".into()),
        unit: unit.map(str::to_owned),
        declarative: true,
    });
    panel.apply(Box::new(Message::Snapshot(Ok(snapshot))));
    panel
}

#[test]
fn r_and_x_restart_or_stop_the_unit_of_the_scheduler() {
    use sysdeck_core::dbus::UnitAction;
    let mut panel = with_scheduler(Some("scx.service"));
    press(&mut panel, KeyCode::Char('R'));
    press(&mut panel, KeyCode::Char('X'));
    assert_eq!(
        sent(&mut panel),
        [
            Command::Scheduler {
                unit: "scx.service".into(),
                action: UnitAction::Restart
            },
            Command::Scheduler {
                unit: "scx.service".into(),
                action: UnitAction::Stop
            },
        ]
    );
}

#[test]
fn without_a_unit_there_is_nothing_to_restart_and_the_panel_says_so() {
    let mut panel = with_scheduler(None);
    press(&mut panel, KeyCode::Char('R'));
    assert!(sent(&mut panel).is_empty());
    assert!(
        panel
            .notice
            .as_deref()
            .unwrap()
            .contains("not run by a systemd unit")
    );
    let mut bare = ready("balanced");
    press(&mut bare, KeyCode::Char('X'));
    assert!(
        sent(&mut bare).is_empty(),
        "a kernel with no sched_ext has none"
    );
}

#[test]
fn a_notice_that_there_is_no_unit_goes_when_a_reading_finds_one() {
    let mut panel = with_scheduler(None);
    press(&mut panel, KeyCode::Char('R'));
    assert!(panel.notice.is_some());
    let mut found = snapshot("balanced");
    found.scheduler = with_scheduler(Some("scx.service"))
        .snapshot()
        .and_then(|s| s.scheduler.clone());
    panel.apply(Box::new(Message::Snapshot(Ok(found))));
    assert!(panel.notice.is_none());
}
