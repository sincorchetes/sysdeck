use super::*;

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
