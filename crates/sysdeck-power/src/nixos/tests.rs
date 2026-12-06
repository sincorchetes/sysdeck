use sysdeck_core::{
    battery_charge::Mode,
    power_profile::{Machine, Profile as SystemProfile},
    power_saving::{Saving, State},
};

use super::*;
use crate::model::{ChargeControl, Profile};

fn snapshot() -> Snapshot {
    Snapshot {
        profiles: vec![Profile {
            name: "balanced".into(),
            driver: "platform_profile".into(),
        }],
        active: "balanced".into(),
        degraded: None,
        holds: vec![],
        battery_aware: None,
        scheduler: None,
        system: None,
        supply: None,
    }
}

fn system() -> System {
    System {
        machine: Machine::Laptop,
        on_battery: false,
        governor: Some("powersave".into()),
        active: Some(SystemProfile::Balanced),
        profiles: vec![],
        savings: vec![],
        charge: None,
    }
}

fn scheduler(name: &str, args: Option<&str>) -> Scheduler {
    Scheduler {
        name: name.into(),
        running: true,
        switch_all: None,
        rejected: None,
        args: args.map(str::to_owned),
        unit: None,
        declarative: true,
    }
}

fn text(snapshot: &Snapshot) -> String {
    config(snapshot, true).unwrap()
}

#[test]
fn the_daemon_is_enabled_when_it_answers() {
    assert!(text(&snapshot()).contains("services.power-profiles-daemon.enable = true;"));
}

#[test]
fn a_machine_that_is_not_declarative_or_has_nothing_has_nothing_to_show() {
    assert_eq!(config(&snapshot(), false), None);
    let mut empty = snapshot();
    empty.profiles.clear();
    assert_eq!(config(&empty, true), None);
}

#[test]
fn the_governor_is_written_only_when_a_profile_of_ours_set_it() {
    let mut snap = snapshot();
    snap.system = Some(system());
    assert!(text(&snap).contains("powerManagement.cpuFreqGovernor = \"powersave\";"));
    snap.system.as_mut().unwrap().active = None;
    assert!(
        !text(&snap).contains("cpuFreqGovernor"),
        "it is the machine's own"
    );
}

#[test]
fn a_limit_or_a_bypass_of_the_battery_is_written_but_a_full_charge_is_not() {
    for (mode, wanted) in [
        (
            Mode::Limit80,
            "\"w /sys/class/power_supply/BAT*/charge_control_end_threshold - - - - 80\"",
        ),
        (
            Mode::Bypass,
            "\"w /sys/class/power_supply/BAT*/charge_behaviour - - - - inhibit-charge\"",
        ),
    ] {
        let mut snap = snapshot();
        let mut sys = system();
        sys.charge = Some(ChargeControl {
            modes: vec![mode],
            active: Some(mode),
        });
        snap.system = Some(sys);
        let text = text(&snap);
        assert!(text.contains(wanted), "{text}");
        assert!(text.contains("systemd.tmpfiles.rules = ["));
    }
    let mut snap = snapshot();
    let mut sys = system();
    sys.charge = Some(ChargeControl {
        modes: vec![Mode::Full],
        active: Some(Mode::Full),
    });
    snap.system = Some(sys);
    assert!(!text(&snap).contains("tmpfiles"));
}

#[test]
fn sata_link_power_is_written_and_usb_autosuspend_is_said_not_to_be() {
    let mut snap = snapshot();
    let mut sys = system();
    sys.savings = vec![
        (Saving::SataLinkPower, State::On),
        (Saving::UsbAutosuspend, State::On),
    ];
    snap.system = Some(sys);
    let text = text(&snap);
    assert!(text.contains("host*/link_power_management_policy - - - - med_power_with_dipm"));
    assert!(text.contains("# USB autosuspend is on, but it is not written"));
    assert!(!text.contains("power/control"));
}

#[test]
fn a_saving_that_is_off_or_mixed_is_not_written() {
    let mut snap = snapshot();
    let mut sys = system();
    sys.savings = vec![
        (Saving::SataLinkPower, State::Off),
        (Saving::UsbAutosuspend, State::Mixed),
    ];
    snap.system = Some(sys);
    let text = text(&snap);
    assert!(!text.contains("tmpfiles") && !text.contains("USB autosuspend"));
}

#[test]
fn the_scheduler_is_named_like_its_program_with_its_plain_arguments() {
    let mut snap = snapshot();
    snap.scheduler = Some(scheduler(
        "lavd_1.1.4_g1a2b3c",
        Some("--autopower --slice-min-us=500"),
    ));
    let text = text(&snap);
    assert!(text.contains("services.scx.enable = true;"));
    assert!(text.contains("services.scx.scheduler = \"scx_lavd\";"));
    assert!(text.contains("services.scx.extraArgs = [ \"--autopower\" \"--slice-min-us=500\" ];"));
}

#[test]
fn a_scheduler_with_an_underscore_in_its_name_and_hostile_arguments() {
    assert_eq!(program("p2dq_1.0.0").as_deref(), Some("scx_p2dq"));
    assert_eq!(program("bpf_land_2.1").as_deref(), Some("scx_bpf_land"));
    assert_eq!(program("bad name_1").as_deref(), None);
    assert_eq!(program(""), None);
    let mut snap = snapshot();
    snap.scheduler = Some(scheduler(
        "rusty_1.0",
        Some("--ok \"; evil = 1; \" notflag $(x)"),
    ));
    let text = text(&snap);
    assert!(text.contains("extraArgs = [ \"--ok\" ];"), "{text}");
    assert!(!text.contains("evil"));
}

#[test]
fn a_scheduler_that_is_not_running_is_not_written() {
    let mut snap = snapshot();
    let mut idle = scheduler("lavd_1", None);
    idle.running = false;
    snap.scheduler = Some(idle);
    assert!(!text(&snap).contains("scx"));
}
