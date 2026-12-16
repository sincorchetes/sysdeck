use futures_util::StreamExt;
use sysdeck_testutil::PrivateBus;
use zbus::{message::Message, names::OwnedErrorName};

use zbus::fdo;

use super::*;
use crate::{
    fake::{Fake, Machine},
    model::{Charge, SystemProfile},
};

fn laptop() -> Machine {
    Machine {
        laptop: true,
        on_battery: true,
        ..Machine::default()
    }
}

#[tokio::test]
async fn a_desktop_has_the_profiles_and_no_battery() {
    let fake = Fake::start(Machine::default()).await;
    let snapshot = Power::new(fake.client().await).snapshot().await.unwrap();
    let names: Vec<&str> = snapshot.profiles.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["power-saver", "balanced", "performance"]);
    assert_eq!(snapshot.active, "balanced");
    assert_eq!(snapshot.battery_aware, Some(true));
    assert_eq!(snapshot.degraded, None);
    assert_eq!(snapshot.holds.len(), 1);
    assert_eq!(snapshot.holds[0].application, "org.game.Play");
    let supply = snapshot.supply.unwrap();
    assert!(!supply.laptop && !supply.on_battery && supply.batteries.is_empty());
}

#[tokio::test]
async fn a_laptop_on_battery_says_what_is_left_and_what_it_draws() {
    let fake = Fake::start(laptop()).await;
    let supply = Power::new(fake.client().await)
        .snapshot()
        .await
        .unwrap()
        .supply
        .unwrap();
    assert!(supply.laptop && supply.on_battery);
    assert_eq!(supply.batteries.len(), 1);
    let battery = &supply.batteries[0];
    assert_eq!(battery.percentage, 67);
    assert_eq!(battery.charge, Charge::Discharging);
    assert_eq!(
        (battery.minutes, battery.milliwatts, battery.health),
        (Some(130), Some(8200), Some(91))
    );
}

#[tokio::test]
async fn a_reason_for_holding_the_performance_back_is_told() {
    let fake = Fake::start(Machine {
        degraded: "high-operating-temperature",
        ..Machine::default()
    })
    .await;
    let snapshot = Power::new(fake.client().await).snapshot().await.unwrap();
    assert_eq!(
        snapshot.degraded.as_deref(),
        Some("high-operating-temperature")
    );
}

#[tokio::test]
async fn a_profile_is_changed_through_the_daemon_and_the_next_reading_shows_it() {
    let fake = Fake::start(Machine::default()).await;
    let power = Power::new(fake.client().await);
    power
        .run(&Command::Set("performance".into()))
        .await
        .unwrap();
    assert_eq!(*fake.calls.lock().unwrap(), ["Set performance"]);
    assert_eq!(power.snapshot().await.unwrap().active, "performance");
}

#[tokio::test]
async fn when_the_daemon_says_no_the_user_reads_why() {
    let fake = Fake::start(Machine {
        refuses: true,
        ..Machine::default()
    })
    .await;
    let reason = Power::new(fake.client().await)
        .run(&Command::Set("performance".into()))
        .await
        .unwrap_err();
    assert!(reason.contains("not allowed"), "{reason}");
}

#[tokio::test]
async fn a_name_that_is_not_a_profile_is_never_sent() {
    let fake = Fake::start(Machine::default()).await;
    let power = Power::new(fake.client().await);
    for bad in ["", "Performance", "a b", "../x"] {
        assert!(
            power.run(&Command::Set(bad.into())).await.is_err(),
            "{bad:?}"
        );
    }
    assert!(fake.calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn without_the_daemon_the_user_is_told_it_is_not_running() {
    let bus = PrivateBus::start();
    let result = Power::new(bus.connect().await).snapshot().await;
    assert_eq!(result.unwrap_err(), Failure::Unavailable);
}

#[tokio::test]
async fn a_change_is_announced_to_whoever_listens() {
    let fake = Fake::start(Machine::default()).await;
    let power = Power::new(fake.client().await);
    let mut changes = power.changes().await.unwrap();
    power
        .run(&Command::Set("performance".into()))
        .await
        .unwrap();
    let news = tokio::time::timeout(std::time::Duration::from_secs(5), changes.next()).await;
    assert!(news.is_ok(), "a signal came");
}

#[tokio::test]
async fn the_icon_hears_of_the_profile_and_the_supply_but_not_of_each_battery_reading() {
    let fake = Fake::start(laptop()).await;
    let power = Power::new(fake.client().await);
    let mut changes = power.changes_of_profile().await.unwrap();
    fake.announce("/org/freedesktop/UPower/devices/battery_BAT0")
        .await;
    assert!(!heard(&mut changes).await, "a battery is not news");
    fake.announce("/org/freedesktop/UPower/PowerProfiles").await;
    assert!(heard(&mut changes).await, "a profile is");
    fake.announce("/org/freedesktop/UPower").await;
    assert!(heard(&mut changes).await, "the supply is");
}

async fn heard(changes: &mut Changes) -> bool {
    let wait = std::time::Duration::from_millis(500);
    tokio::time::timeout(wait, changes.next()).await.is_ok()
}

fn method_error(name: &str, message: Option<&str>) -> zbus::Error {
    let reply = Message::method_call("/", "Anything").build(&()).unwrap();
    zbus::Error::MethodError(
        OwnedErrorName::try_from(name).unwrap(),
        message.map(str::to_owned),
        reply,
    )
}

#[test]
fn a_missing_service_is_told_in_both_of_the_ways_the_bus_has() {
    let typed = zbus::Error::FDO(Box::new(fdo::Error::ServiceUnknown("x".into())));
    assert_eq!(failure(&typed), Failure::Unavailable);
    let plain = method_error("org.freedesktop.DBus.Error.NameHasNoOwner", None);
    assert_eq!(failure(&plain), Failure::Unavailable);
    assert!(
        matches!(failure(&zbus::Error::Failure("odd".into())), Failure::Other(m) if m.contains("odd"))
    );
}

#[test]
fn the_reason_of_the_daemon_is_what_the_user_reads_or_else_the_name_of_the_error() {
    assert_eq!(
        describe(&method_error("org.x.Error.Denied", Some("Not allowed"))),
        "Not allowed"
    );
    assert_eq!(
        describe(&method_error("org.x.Error.Denied", None)),
        "Denied"
    );
}

/// A tree of `/sys` for a desktop that is in the balanced profile of sysdeck.
fn sys_tree() -> std::path::PathBuf {
    use std::sync::atomic::{AtomicU32, Ordering};
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let root = std::env::temp_dir().join(format!(
        "sysdeck-power-sys-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let put = |path: &str, text: &str| {
        let file = root.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    };
    let cpu = "devices/system/cpu/cpu0/cpufreq";
    put(
        &format!("{cpu}/scaling_available_governors"),
        "performance powersave\n",
    );
    put(&format!("{cpu}/scaling_governor"), "powersave\n");
    put(
        &format!("{cpu}/energy_performance_available_preferences"),
        "default performance balance_performance balance_power power\n",
    );
    put(&format!("{cpu}/energy_performance_preference"), "default\n");
    put("devices/system/cpu/cpufreq/boost", "1\n");
    put(
        "class/platform-profile/platform-profile-0/profile",
        "balanced\n",
    );
    put(
        "class/platform-profile/platform-profile-0/choices",
        "low-power balanced performance\n",
    );
    root
}

#[tokio::test]
async fn the_system_profiles_are_read_from_sys_and_the_one_in_use_is_told() {
    let fake = Fake::start(Machine::default()).await;
    let root = sys_tree();
    let snapshot = reading(fake.client().await, root.clone())
        .snapshot()
        .await
        .unwrap();
    let system = snapshot.system.unwrap();
    assert_eq!(system.active, Some(SystemProfile::Balanced));
    assert_eq!(system.profiles.len(), 4);
    assert!(system.profiles.iter().all(|(_, why)| why.is_none()));
    let _ = std::fs::remove_dir_all(root);
}

#[tokio::test]
async fn a_machine_with_nothing_to_change_has_no_system_section() {
    let fake = Fake::start(Machine::default()).await;
    let empty = std::env::temp_dir().join(format!("sysdeck-power-empty-{}", std::process::id()));
    std::fs::create_dir_all(&empty).unwrap();
    let snapshot = reading(fake.client().await, empty.clone())
        .snapshot()
        .await
        .unwrap();
    assert!(snapshot.system.is_none());
    let _ = std::fs::remove_dir_all(empty);
}

#[tokio::test]
async fn a_system_profile_is_asked_of_sysdeck_powerd_by_a_key_press_so_polkit_may_ask() {
    let fake = Fake::with_sysdeck_power(Machine::default()).await;
    let power = Power::new(fake.client().await);
    power
        .run(&Command::ApplySystem(SystemProfile::PowerSave))
        .await
        .unwrap();
    assert_eq!(*fake.calls.lock().unwrap(), ["Apply power-save true"]);
}

#[tokio::test]
async fn without_sysdeck_powerd_the_user_is_told_how_to_turn_it_on() {
    let fake = Fake::start(Machine::default()).await;
    let reason = Power::new(fake.client().await)
        .run(&Command::ApplySystem(SystemProfile::Balanced))
        .await
        .unwrap_err();
    assert!(
        reason.contains("services.sysdeckd.power.enable"),
        "{reason}"
    );
}

#[tokio::test]
async fn the_savings_are_read_on_a_laptop_and_left_out_of_a_desktop() {
    let fake = Fake::start(Machine::default()).await;
    let root = sys_tree();
    let put = |path: &str, text: &str| {
        let file = root.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    };
    put("bus/usb/devices/1-1/power/control", "auto\n");
    let savings = |snapshot: crate::model::Snapshot| snapshot.system.unwrap().savings;
    let desktop = reading(fake.client().await, root.clone())
        .snapshot()
        .await
        .unwrap();
    assert!(savings(desktop).is_empty());
    put("class/power_supply/BAT0/type", "Battery\n");
    let laptop = reading(fake.client().await, root.clone())
        .snapshot()
        .await
        .unwrap();
    assert_eq!(
        savings(laptop),
        [(
            crate::model::Saving::UsbAutosuspend,
            crate::model::SavingState::On
        )]
    );
    let _ = std::fs::remove_dir_all(root);
}

#[tokio::test]
async fn a_change_of_supply_is_asked_of_sysdeck_powerd_without_interaction() {
    let fake = Fake::with_sysdeck_power(Machine::default()).await;
    let power = Power::new(fake.client().await);
    power
        .run(&Command::ApplyAuto(SystemProfile::Balanced))
        .await
        .unwrap();
    assert_eq!(*fake.calls.lock().unwrap(), ["Apply balanced false"]);
    assert!(Command::ApplyAuto(SystemProfile::Balanced).rereads());
    assert!(!Command::SetAuto(true).rereads());
}

#[tokio::test]
async fn the_ways_of_charging_are_read_from_sys_when_the_machine_has_the_files() {
    let fake = Fake::start(Machine::default()).await;
    let root = sys_tree();
    let put = |path: &str, text: &str| {
        let file = root.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    };
    let charge = |snapshot: crate::model::Snapshot| snapshot.system.unwrap().charge;
    let before = reading(fake.client().await, root.clone())
        .snapshot()
        .await
        .unwrap();
    assert_eq!(charge(before), None);
    put("class/power_supply/BAT0/type", "Battery\n");
    put(
        "class/power_supply/BAT0/charge_control_end_threshold",
        "80\n",
    );
    put(
        "class/power_supply/BAT0/charge_behaviour",
        "[auto] inhibit-charge\n",
    );
    let after = reading(fake.client().await, root.clone())
        .snapshot()
        .await
        .unwrap();
    let charge = charge(after).unwrap();
    assert_eq!(charge.active, Some(crate::model::ChargeMode::Limit80));
    assert_eq!(charge.modes.len(), 3);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn switching_a_saving_is_followed_by_a_reading() {
    let command = Command::SetSaving {
        saving: crate::model::Saving::SataLinkPower,
        on: true,
    };
    assert!(command.rereads());
}

#[test]
fn applying_a_system_profile_or_asking_to_read_again_is_followed_by_a_reading() {
    assert!(Command::ApplySystem(SystemProfile::Balanced).rereads());
    assert!(Command::Refresh.rereads());
    assert!(!Command::Set("balanced".into()).rereads());
}

/// A `Power` that reads `sys` for `/sys` and finds nothing in `/proc`.
fn reading(connection: zbus::Connection, sys: std::path::PathBuf) -> Power {
    Power::reading(
        connection,
        sys,
        "/nonexistent/proc".into(),
        "/nonexistent/NIXOS".into(),
    )
}

/// A tree with `/sys` and `/proc` of a machine where scx_lavd is the scheduler, and its marker
/// of a declarative configuration.
fn scheduler_tree() -> std::path::PathBuf {
    use std::sync::atomic::{AtomicU32, Ordering};
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let root = std::env::temp_dir().join(format!(
        "sysdeck-power-sched-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let put = |path: &str, text: &str| {
        let file = root.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    };
    put("sys/kernel/sched_ext/state", "enabled\n");
    put("sys/kernel/sched_ext/root/ops", "lavd_1.1.4\n");
    put("proc/1491/comm", "scx_lavd\n");
    put("proc/1491/cmdline", "/bin/scx_lavd\0--autopower\0");
    put("NIXOS", "");
    root
}

#[tokio::test]
async fn the_scheduler_is_read_with_the_unit_that_runs_it_and_whether_the_machine_is_declarative() {
    let fake = Fake::with_systemd(Machine::default()).await;
    let root = scheduler_tree();
    let power = Power::reading(
        fake.client().await,
        root.join("sys"),
        root.join("proc"),
        root.join("NIXOS"),
    );
    let scheduler = power.snapshot().await.unwrap().scheduler.unwrap();
    assert_eq!(
        (scheduler.running, scheduler.name.as_str()),
        (true, "lavd_1.1.4")
    );
    assert_eq!(scheduler.args.as_deref(), Some("--autopower"));
    assert_eq!(scheduler.unit.as_deref(), Some("scx.service"));
    assert!(scheduler.declarative);
    let _ = std::fs::remove_dir_all(root);
}

#[tokio::test]
async fn without_systemd_knowing_the_process_the_scheduler_has_no_unit() {
    let fake = Fake::start(Machine::default()).await;
    let root = scheduler_tree();
    let power = Power::reading(
        fake.client().await,
        root.join("sys"),
        root.join("proc"),
        root.join("nothing"),
    );
    let scheduler = power.snapshot().await.unwrap().scheduler.unwrap();
    assert!(scheduler.unit.is_none() && !scheduler.declarative);
    let _ = std::fs::remove_dir_all(root);
}

#[tokio::test]
async fn the_unit_of_the_scheduler_is_restarted_or_stopped_through_systemd_from_a_key_press() {
    use sysdeck_core::dbus::UnitAction;
    let fake = Fake::with_systemd(Machine::default()).await;
    let power = Power::new(fake.client().await);
    for action in [UnitAction::Restart, UnitAction::Stop] {
        power
            .run(&Command::Scheduler {
                unit: "scx.service".into(),
                action,
            })
            .await
            .unwrap();
    }
    assert_eq!(
        *fake.calls.lock().unwrap(),
        ["RestartUnit scx.service", "StopUnit scx.service"]
    );
    let refused = power
        .run(&Command::Scheduler {
            unit: "not-a-unit".into(),
            action: UnitAction::Stop,
        })
        .await
        .unwrap_err();
    assert!(refused.contains("does not apply"), "{refused}");
}

#[test]
fn a_command_on_the_scheduler_is_followed_by_a_reading() {
    assert!(
        Command::Scheduler {
            unit: "scx.service".into(),
            action: sysdeck_core::dbus::UnitAction::Restart
        }
        .rereads()
    );
}
