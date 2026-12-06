use ratatui::{Terminal, backend::TestBackend};
use sysdeck_panel::PanelView;

use crate::{
    job::Message,
    model::{
        Battery, Charge, Hold, Machine, Profile, Refusal, Snapshot, Supply, System, SystemProfile,
    },
    panel::PowerPanel,
    power::Failure,
};

fn screen(panel: &mut PowerPanel, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(110, height)).unwrap();
    terminal.draw(|f| panel.draw(f, f.area())).unwrap();
    terminal.backend().to_string()
}

fn snapshot() -> Snapshot {
    Snapshot {
        profiles: ["power-saver", "balanced", "performance"]
            .iter()
            .map(|n| Profile {
                name: (*n).into(),
                driver: "amd_pstate".into(),
            })
            .collect(),
        active: "balanced".into(),
        degraded: None,
        holds: vec![],
        battery_aware: None,
        supply: Some(Supply {
            on_battery: false,
            laptop: false,
            batteries: vec![],
        }),
        system: None,
        scheduler: None,
    }
}

fn panel_with(snapshot: Snapshot) -> PowerPanel {
    let mut panel = PowerPanel::new();
    panel.apply(Box::new(Message::Snapshot(Ok(snapshot))));
    panel
}

#[test]
fn the_profiles_are_listed_with_the_one_in_use_marked_and_the_driver_shown() {
    let text = screen(&mut panel_with(snapshot()), 14);
    assert!(
        text.contains("\u{25cf} Balanced") && text.contains("\u{25cb} Performance"),
        "{text}"
    );
    assert!(
        text.contains("[amd_pstate]") && text.contains("Full speed"),
        "{text}"
    );
    let order = ["Performance", "Balanced", "Power saver"].map(|n| text.find(n).unwrap());
    assert!(order[0] < order[1] && order[1] < order[2], "{text}");
}

#[test]
fn a_desktop_says_it_has_no_battery_and_a_laptop_on_battery_says_all_it_knows() {
    let text = screen(&mut panel_with(snapshot()), 14);
    assert!(
        text.contains("AC power") && text.contains("desktop, no battery"),
        "{text}"
    );
    let mut on_battery = snapshot();
    on_battery.supply = Some(Supply {
        on_battery: true,
        laptop: true,
        batteries: vec![Battery {
            model: "BAT0".into(),
            percentage: 67,
            charge: Charge::Discharging,
            minutes: Some(130),
            milliwatts: Some(8200),
            health: Some(91),
        }],
    });
    let text = screen(&mut panel_with(on_battery), 14);
    for part in [
        "Battery",
        "laptop",
        "67 %",
        "discharging",
        "2 h 10 min left",
        "8.2 W",
        "health 91 %",
    ] {
        assert!(text.contains(part), "{part}: {text}");
    }
}

#[test]
fn a_charging_battery_says_how_long_until_it_is_full_and_a_short_time_is_only_minutes() {
    let mut charging = snapshot();
    charging.supply = Some(Supply {
        on_battery: false,
        laptop: true,
        batteries: vec![Battery {
            model: "BAT0".into(),
            percentage: 50,
            charge: Charge::Charging,
            minutes: Some(45),
            milliwatts: None,
            health: None,
        }],
    });
    let text = screen(&mut panel_with(charging), 14);
    assert!(
        text.contains("45 min until full") && text.contains("charging"),
        "{text}"
    );
}

#[test]
fn what_holds_the_performance_back_and_who_holds_a_profile_is_told() {
    let mut held = snapshot();
    held.degraded = Some("high-operating-temperature".into());
    held.holds = vec![Hold {
        profile: "performance".into(),
        application: "org.game\u{1b}".into(),
        reason: "Playing".into(),
    }];
    held.battery_aware = Some(true);
    let text = screen(&mut panel_with(held), 24);
    assert!(text.contains("held back: the machine is too hot"), "{text}");
    assert!(
        text.contains("org.game? keeps Performance (Playing)"),
        "{text}"
    );
    assert!(text.contains("Goes to Power saver by itself"), "{text}");
}

#[test]
fn without_the_daemon_or_while_reading_the_panel_says_so() {
    let mut loading = PowerPanel::new();
    assert!(screen(&mut loading, 6).contains("Reading"));
    let mut gone = PowerPanel::new();
    gone.apply(Box::new(Message::Snapshot(Err(Failure::Unavailable))));
    assert!(screen(&mut gone, 6).contains("power-profiles-daemon is not running"));
    let mut odd = PowerPanel::new();
    odd.apply(Box::new(Message::Snapshot(Err(Failure::Other(
        "boom".into(),
    )))));
    assert!(screen(&mut odd, 6).contains("boom"));
}

#[test]
fn without_upower_the_panel_says_it_does_not_know_where_the_power_comes_from() {
    let mut no_upower = snapshot();
    no_upower.supply = None;
    assert!(screen(&mut panel_with(no_upower), 14).contains("UPower is not running"));
}

#[test]
fn a_pending_change_and_a_refusal_are_told_at_the_bottom() {
    let mut panel = panel_with(snapshot());
    panel.pending = 1;
    assert!(screen(&mut panel, 24).contains("Working..."));
    panel.pending = 0;
    panel.notice = Some("nope".into());
    assert!(screen(&mut panel, 24).contains("nope"));
}

#[test]
fn the_place_of_each_row_is_kept_for_the_clicks() {
    let mut panel = panel_with(snapshot());
    screen(&mut panel, 20);
    let rows: Vec<_> = panel.hits.iter().map(|(_, r)| r.clone()).collect();
    assert_eq!(rows.len(), 3, "the three profiles of the daemon");
    assert!(
        panel.hits.windows(2).all(|w| w[0].0 < w[1].0),
        "in the order they are drawn"
    );
    assert_eq!(panel.columns.1 - panel.columns.0, 110);
}

fn with_system(machine: Machine, on_battery: bool, active: Option<SystemProfile>) -> Snapshot {
    let mut snapshot = snapshot();
    snapshot.system = Some(System {
        machine,
        governor: None,
        on_battery,
        active,
        profiles: SystemProfile::ALL
            .iter()
            .map(|p| {
                let why = (on_battery
                    && machine == Machine::Laptop
                    && *p == SystemProfile::FullPerformance)
                    .then_some(Refusal::NeedsMains);
                (*p, why)
            })
            .collect(),
        savings: vec![],
        charge: None,
    });
    snapshot
}

#[test]
fn the_system_profiles_are_a_section_with_the_one_in_use_marked_and_the_kind_of_machine() {
    let mut panel = panel_with(with_system(
        Machine::Desktop,
        false,
        Some(SystemProfile::Balanced),
    ));
    let text = screen(&mut panel, 24);
    assert!(text.contains("System profile (desktop)"), "{text}");
    for name in ["Full performance", "Power save"] {
        assert!(text.contains(name), "{name}: {text}");
    }
    assert!(
        text.contains("\u{25cf} Balanced      ") || text.contains("\u{25cf} Balanced"),
        "{text}"
    );
    assert_eq!(
        panel.hits.len(),
        7,
        "three of the daemon and four of the system"
    );
}

#[test]
fn a_laptop_on_battery_shows_that_full_performance_needs_the_mains() {
    let mut panel = panel_with(with_system(Machine::Laptop, true, None));
    let text = screen(&mut panel, 24);
    assert!(text.contains("laptop on battery"), "{text}");
    assert!(text.contains("(needs the mains)"), "{text}");
}

#[test]
fn a_machine_with_nothing_for_a_system_profile_to_change_says_so() {
    let text = screen(&mut panel_with(snapshot()), 24);
    assert!(
        text.contains("offers no setting for a system profile"),
        "{text}"
    );
}

fn with_scheduler(scheduler: Option<crate::model::Scheduler>) -> Snapshot {
    let mut snapshot = snapshot();
    snapshot.scheduler = scheduler;
    snapshot
}

fn lavd(unit: Option<&str>, declarative: bool) -> crate::model::Scheduler {
    crate::model::Scheduler {
        name: "lavd_1.1.4".into(),
        running: true,
        switch_all: Some(false),
        rejected: Some(7),
        args: Some("--autopower".into()),
        unit: unit.map(str::to_owned),
        declarative,
    }
}

#[test]
fn the_scheduler_in_charge_is_shown_with_how_it_was_started_who_runs_it_and_the_keys() {
    let text = screen(
        &mut panel_with(with_scheduler(Some(lavd(Some("scx.service"), true)))),
        40,
    );
    for part in [
        "CPU scheduler",
        "lavd_1.1.4",
        "sched_ext",
        "started with --autopower",
        "7 tasks turned away",
        "only some tasks",
        "run by scx.service",
        "R: restart",
        "services.scx",
    ] {
        assert!(text.contains(part), "{part}: {text}");
    }
}

#[test]
fn a_scheduler_with_no_unit_says_it_cannot_be_restarted_from_here_and_the_kernels_own_is_told() {
    let text = screen(&mut panel_with(with_scheduler(Some(lavd(None, false)))), 40);
    assert!(
        text.contains("not run by a systemd unit") && !text.contains("R: restart"),
        "{text}"
    );
    let mut own = lavd(None, false);
    own.running = false;
    assert!(
        screen(&mut panel_with(with_scheduler(Some(own))), 40)
            .contains("kernel's own scheduler is in charge")
    );
    assert!(screen(&mut panel_with(snapshot()), 40).contains("no sched_ext"));
}
