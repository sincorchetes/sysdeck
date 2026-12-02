use ratatui::{Terminal, backend::TestBackend};
use sysdeck_panel::PanelView;

use crate::{
    job::Message,
    model::{Battery, Charge, Hold, Profile, Snapshot, Supply},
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
    assert!(screen(&mut panel, 16).contains("Working..."));
    panel.pending = 0;
    panel.notice = Some("nope".into());
    assert!(screen(&mut panel, 16).contains("nope"));
}

#[test]
fn the_place_of_the_profiles_is_kept_for_the_clicks() {
    let mut panel = panel_with(snapshot());
    screen(&mut panel, 14);
    assert_eq!(panel.area.height, 3);
    assert!(panel.area.y >= 2);
}
