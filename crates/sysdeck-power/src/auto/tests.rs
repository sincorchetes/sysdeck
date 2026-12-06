use crossterm::event::KeyCode;
use sysdeck_panel::{Focus, PanelView};

use super::*;
use crate::{
    job::Message,
    model::{Profile, Refusal, System},
};

fn snapshot(machine: Machine, on_battery: bool, active: Option<SystemProfile>) -> Snapshot {
    let refused = |p: SystemProfile| {
        (on_battery && machine == Machine::Laptop && p == SystemProfile::FullPerformance)
            .then_some(Refusal::NeedsMains)
    };
    Snapshot {
        profiles: vec![Profile {
            name: "balanced".into(),
            driver: "d".into(),
        }],
        active: "balanced".into(),
        degraded: None,
        holds: vec![],
        battery_aware: None,
        scheduler: None,
        supply: None,
        system: Some(System {
            machine,
            on_battery,
            governor: None,
            active,
            profiles: SystemProfile::ALL
                .iter()
                .map(|p| (*p, refused(*p)))
                .collect(),
            savings: vec![],
            charge: None,
        }),
    }
}

fn laptop(on_battery: bool, active: Option<SystemProfile>) -> Snapshot {
    snapshot(Machine::Laptop, on_battery, active)
}

#[test]
fn nothing_is_done_when_sysdeck_starts_only_when_the_supply_changes() {
    let mut auto = Auto::new(true);
    assert_eq!(auto.consider(&laptop(true, None)), None);
    assert_eq!(auto.consider(&laptop(true, None)), None, "no change");
    assert_eq!(
        auto.consider(&laptop(false, None)),
        Some(SystemProfile::FullPerformance)
    );
    assert_eq!(auto.consider(&laptop(false, None)), None);
    assert_eq!(
        auto.consider(&laptop(true, Some(SystemProfile::FullPerformance))),
        Some(SystemProfile::Balanced)
    );
}

#[test]
fn a_profile_chosen_by_hand_is_not_undone_by_the_next_reading() {
    let mut auto = Auto::new(true);
    auto.consider(&laptop(true, None));
    for _ in 0..3 {
        let by_hand = Some(SystemProfile::PowerSave);
        assert_eq!(auto.consider(&laptop(true, by_hand)), None);
    }
}

#[test]
fn it_does_nothing_when_off_or_when_what_is_wanted_is_already_set() {
    let mut off = Auto::new(false);
    off.consider(&laptop(true, None));
    assert_eq!(off.consider(&laptop(false, None)), None);
    let mut on = Auto::new(true);
    on.consider(&laptop(true, None));
    let set = Some(SystemProfile::FullPerformance);
    assert_eq!(on.consider(&laptop(false, set)), None);
}

#[test]
fn a_desktop_has_nothing_to_follow() {
    let mut auto = Auto::new(true);
    auto.consider(&snapshot(Machine::Desktop, true, None));
    assert_eq!(
        auto.consider(&snapshot(Machine::Desktop, false, None)),
        None
    );
    assert!(!applies(&snapshot(Machine::Desktop, false, None)));
    assert!(applies(&laptop(false, None)));
}

fn panel_with(snapshot: Snapshot) -> PowerPanel {
    let mut panel = PowerPanel::new();
    panel.apply(Box::new(Message::Snapshot(Ok(snapshot))));
    panel
}

fn sent(panel: &mut PowerPanel) -> Vec<Command> {
    std::iter::from_fn(|| panel.waiting.as_mut()?.try_recv().ok()).collect()
}

fn press_a(panel: &mut PowerPanel) {
    assert!(panel.handle_key(KeyCode::Char('A'), Focus::Work).is_empty());
}

#[test]
fn it_is_on_by_default_and_a_saved_choice_reaches_the_panel() {
    let mut panel = PowerPanel::new();
    assert!(panel.auto);
    panel.apply(Box::new(Message::Auto(false)));
    assert!(!panel.auto);
}

#[test]
fn a_in_a_laptop_turns_it_off_and_on_and_turning_it_on_applies_what_suits_now() {
    let mut panel = panel_with(laptop(false, Some(SystemProfile::Balanced)));
    press_a(&mut panel);
    assert!(!panel.auto);
    assert_eq!(sent(&mut panel), [Command::SetAuto(false)]);
    press_a(&mut panel);
    assert!(panel.auto);
    assert_eq!(
        sent(&mut panel),
        [
            Command::SetAuto(true),
            Command::ApplySystem(SystemProfile::FullPerformance)
        ]
    );
}

#[test]
fn turning_it_on_does_not_apply_what_is_set_or_what_the_machine_refuses() {
    let mut panel = panel_with(laptop(true, Some(SystemProfile::Balanced)));
    press_a(&mut panel);
    press_a(&mut panel);
    assert_eq!(
        sent(&mut panel),
        [Command::SetAuto(false), Command::SetAuto(true)]
    );
}

#[test]
fn a_desktop_says_the_option_is_not_for_it_and_changes_nothing() {
    let mut panel = panel_with(snapshot(Machine::Desktop, false, None));
    press_a(&mut panel);
    assert!(panel.auto);
    assert!(sent(&mut panel).is_empty());
    assert!(panel.notice.is_some());
}

#[test]
fn the_choice_is_saved_in_the_configuration_and_is_on_when_nothing_was_saved() {
    use sysdeck_core::config::Store;
    let dir = std::env::temp_dir().join(format!("sysdeck-auto-{}", std::process::id()));
    let store = Store::at(dir.join("config.toml"));
    assert!(store.load().config.auto_power_on());
    store.update(|c| c.auto_power = Some(false)).unwrap();
    assert!(!store.load().config.auto_power_on());
    store.update(|c| c.folded = true).unwrap();
    assert!(
        !store.load().config.auto_power_on(),
        "another writer keeps it"
    );
    let _ = std::fs::remove_dir_all(dir);
}
