use crate::model::{ChargeControl, Machine, Profile, Refusal, System};

use super::*;

fn snapshot() -> Snapshot {
    Snapshot {
        profiles: ["power-saver", "balanced", "performance"]
            .iter()
            .map(|name| Profile {
                name: (*name).into(),
                driver: "amd_pstate".into(),
            })
            .collect(),
        active: "balanced".into(),
        degraded: None,
        holds: vec![],
        battery_aware: None,
        supply: None,
        system: None,
        scheduler: None,
    }
}

/// A laptop on its battery with a system profile in use, a saving half on and a way to charge.
fn laptop() -> Snapshot {
    let mut snapshot = snapshot();
    snapshot.system = Some(System {
        machine: Machine::Laptop,
        on_battery: true,
        governor: None,
        active: Some(SystemProfile::Balanced),
        profiles: SystemProfile::ALL
            .iter()
            .map(|profile| {
                let why =
                    (*profile == SystemProfile::FullPerformance).then_some(Refusal::NeedsMains);
                (*profile, why)
            })
            .collect(),
        savings: vec![
            (Saving::UsbAutosuspend, SavingState::Mixed),
            (Saving::SataLinkPower, SavingState::On),
        ],
        charge: Some(ChargeControl {
            modes: vec![ChargeMode::Full, ChargeMode::Limit80],
            active: Some(ChargeMode::Full),
        }),
    });
    snapshot
}

fn pin_of<T>(choices: &[Choice<T>], what: impl Fn(&T) -> bool) -> Pin {
    choices
        .iter()
        .find(|choice| what(&choice.what))
        .unwrap()
        .pin
        .clone()
}

#[test]
fn the_profiles_of_the_daemon_go_from_the_most_power_to_the_least_with_the_one_in_use_marked() {
    let view = view_of(&snapshot());
    let names: Vec<_> = view.profiles.iter().map(|c| c.what.as_str()).collect();
    assert_eq!(names, ["performance", "balanced", "power-saver"]);
    let on: Vec<_> = view.profiles.iter().map(|c| c.on).collect();
    assert_eq!(on, [false, true, false]);
    assert!(view.system.is_empty() && view.savings.is_empty() && view.charge.is_empty());
}

#[test]
fn what_the_machine_does_not_take_now_is_there_but_cannot_be_chosen() {
    let view = view_of(&laptop());
    let full = view
        .system
        .iter()
        .find(|c| c.what == SystemProfile::FullPerformance)
        .unwrap();
    assert!(!full.enabled);
    assert!(view.system.iter().filter(|c| c.enabled).count() == 3);
    assert_eq!(view.system_active, Some(SystemProfile::Balanced));
}

#[test]
fn a_saving_that_is_half_on_counts_as_off_and_choosing_it_turns_it_on() {
    let view = view_of(&laptop());
    let usb = pin_of(&view.savings, |s| *s == Saving::UsbAutosuspend);
    assert_eq!(
        plan(&laptop(), &usb),
        Ok(Command::SetSaving {
            saving: Saving::UsbAutosuspend,
            on: true
        })
    );
    let sata = pin_of(&view.savings, |s| *s == Saving::SataLinkPower);
    assert_eq!(
        plan(&laptop(), &sata),
        Ok(Command::SetSaving {
            saving: Saving::SataLinkPower,
            on: false
        })
    );
}

#[test]
fn a_profile_that_is_not_in_use_is_set_and_the_one_in_use_does_nothing() {
    let view = view_of(&laptop());
    let fast = pin_of(&view.profiles, |name| name == "performance");
    assert_eq!(
        plan(&laptop(), &fast),
        Ok(Command::Set("performance".into()))
    );
    let now = pin_of(&view.profiles, |name| name == "balanced");
    assert_eq!(plan(&laptop(), &now), Ok(Command::Refresh));
    let system = pin_of(&view.system, |p| *p == SystemProfile::PowerSave);
    assert_eq!(
        plan(&laptop(), &system),
        Ok(Command::ApplySystem(SystemProfile::PowerSave))
    );
    let charge = pin_of(&view.charge, |m| *m == ChargeMode::Limit80);
    assert_eq!(
        plan(&laptop(), &charge),
        Ok(Command::SetCharge(ChargeMode::Limit80))
    );
}

#[test]
fn a_choice_is_refused_when_what_was_seen_is_not_what_is_there() {
    let seen = view_of(&laptop());
    let fast = pin_of(&seen.profiles, |name| name == "performance");
    let mut changed = laptop();
    changed.active = "performance".into();
    assert_eq!(
        plan(&changed, &fast),
        Err(Chosen::Changed),
        "changed by itself"
    );
    changed.profiles.retain(|p| p.name != "performance");
    assert_eq!(plan(&changed, &fast), Err(Chosen::Changed), "gone");

    let usb = pin_of(&seen.savings, |s| *s == Saving::UsbAutosuspend);
    let mut moved = laptop();
    moved.system.as_mut().unwrap().savings[0].1 = SavingState::On;
    assert_eq!(plan(&moved, &usb), Err(Chosen::Changed), "the saving moved");

    let full = pin_of(&seen.system, |p| *p == SystemProfile::FullPerformance);
    assert_eq!(
        plan(&laptop(), &full),
        Err(Chosen::Changed),
        "needs the mains"
    );
    let limit = pin_of(&seen.charge, |m| *m == ChargeMode::Limit80);
    let mut lost = laptop();
    lost.system.as_mut().unwrap().charge = None;
    assert_eq!(
        plan(&lost, &limit),
        Err(Chosen::Changed),
        "no way to charge"
    );
    assert_eq!(
        plan(&snapshot(), &limit),
        Err(Chosen::Changed),
        "no system part"
    );
}
