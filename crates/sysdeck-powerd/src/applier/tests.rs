use std::{
    fs,
    os::unix::fs::PermissionsExt,
    sync::atomic::{AtomicU32, Ordering},
};

use super::*;

struct Tree(PathBuf);

impl Tree {
    fn amd() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let root = std::env::temp_dir().join(format!(
            "sysdeck-powerd-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let tree = Self(root);
        for cpu in 0..2 {
            let dir = format!("devices/system/cpu/cpu{cpu}/cpufreq");
            tree.put(
                &format!("{dir}/scaling_available_governors"),
                "performance powersave\n",
            );
            tree.put(&format!("{dir}/scaling_governor"), "powersave\n");
            tree.put(
                &format!("{dir}/energy_performance_available_preferences"),
                "default performance balance_performance balance_power power\n",
            );
            tree.put(
                &format!("{dir}/energy_performance_preference"),
                "balance_performance\n",
            );
        }
        tree.put("devices/system/cpu/cpufreq/boost", "1\n");
        tree.put(
            "class/platform-profile/platform-profile-0/profile",
            "balanced\n",
        );
        tree.put(
            "class/platform-profile/platform-profile-0/choices",
            "low-power balanced performance\n",
        );
        tree
    }

    fn put(&self, path: &str, text: &str) {
        let file = self.0.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }

    fn read(&self, path: &str) -> String {
        fs::read_to_string(self.0.join(path))
            .unwrap()
            .trim()
            .to_owned()
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_profile_is_written_to_every_processor_and_to_boost_and_the_platform() {
    let tree = Tree::amd();
    let done = Kernel::at(tree.0.clone())
        .apply(Profile::PowerSave)
        .unwrap();
    assert_eq!(done, 2 + 2 + 1 + 1);
    for cpu in 0..2 {
        assert_eq!(
            tree.read(&format!(
                "devices/system/cpu/cpu{cpu}/cpufreq/scaling_governor"
            )),
            "powersave"
        );
        assert_eq!(
            tree.read(&format!(
                "devices/system/cpu/cpu{cpu}/cpufreq/energy_performance_preference"
            )),
            "power"
        );
    }
    assert_eq!(tree.read("devices/system/cpu/cpufreq/boost"), "0");
    assert_eq!(
        tree.read("class/platform-profile/platform-profile-0/profile"),
        "low-power"
    );
}

#[test]
fn full_performance_turns_boost_on_and_a_file_that_reads_the_other_way_is_given_the_other_value() {
    let tree = Tree::amd();
    Kernel::at(tree.0.clone())
        .apply(Profile::FullPerformance)
        .unwrap();
    assert_eq!(
        tree.read("devices/system/cpu/cpu0/cpufreq/scaling_governor"),
        "performance"
    );
    assert_eq!(tree.read("devices/system/cpu/cpufreq/boost"), "1");
    let intel = Tree::amd();
    fs::remove_file(intel.0.join("devices/system/cpu/cpufreq/boost")).unwrap();
    intel.put("devices/system/cpu/intel_pstate/no_turbo", "1\n");
    Kernel::at(intel.0.clone())
        .apply(Profile::FullPerformance)
        .unwrap();
    assert_eq!(
        intel.read("devices/system/cpu/intel_pstate/no_turbo"),
        "0",
        "no_turbo 0 is boost on"
    );
    Kernel::at(intel.0.clone())
        .apply(Profile::PowerSave)
        .unwrap();
    assert_eq!(intel.read("devices/system/cpu/intel_pstate/no_turbo"), "1");
}

#[test]
fn a_laptop_on_battery_is_refused_full_performance_and_nothing_is_written() {
    let tree = Tree::amd();
    tree.put("class/power_supply/BAT0/type", "Battery\n");
    tree.put("class/power_supply/BAT0/status", "Discharging\n");
    let result = Kernel::at(tree.0.clone()).apply(Profile::FullPerformance);
    assert_eq!(result, Err(ApplyError::Refused(Refusal::NeedsMains)));
    assert_eq!(
        tree.read("devices/system/cpu/cpu0/cpufreq/scaling_governor"),
        "powersave"
    );
}

#[test]
fn a_machine_that_offers_nothing_is_refused() {
    let tree =
        Tree(std::env::temp_dir().join(format!("sysdeck-powerd-empty-{}", std::process::id())));
    fs::create_dir_all(&tree.0).unwrap();
    assert_eq!(
        Kernel::at(tree.0.clone()).apply(Profile::Balanced),
        Err(ApplyError::Refused(Refusal::NothingToSet))
    );
}

#[test]
fn files_that_cannot_be_written_are_told_and_the_rest_is_still_written() {
    let tree = Tree::amd();
    let locked = tree
        .0
        .join("devices/system/cpu/cpu1/cpufreq/scaling_governor");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o444)).unwrap();
    let writable = fs::OpenOptions::new().write(true).open(&locked).is_ok();
    let result = Kernel::at(tree.0.clone()).apply(Profile::PowerSave);
    if writable {
        assert!(result.is_ok(), "running as root: nothing is locked");
        return;
    }
    let Err(ApplyError::Failed(why)) = result else {
        panic!("a failure");
    };
    assert!(
        why.starts_with("1 not written") && why.contains("cpu1"),
        "{why}"
    );
    assert_eq!(
        tree.read("devices/system/cpu/cpu0/cpufreq/scaling_governor"),
        "powersave"
    );
    assert_eq!(
        tree.read("devices/system/cpu/cpufreq/boost"),
        "0",
        "the others were written"
    );
}

#[test]
fn a_file_that_is_not_there_is_never_created() {
    let tree = Tree::amd();
    assert!(
        put(
            &tree
                .0
                .join("devices/system/cpu/cpu9/cpufreq/scaling_governor"),
            "x"
        )
        .is_err()
    );
    assert!(!tree.0.join("devices/system/cpu/cpu9").exists());
}

#[test]
fn a_saving_writes_the_value_of_its_state_to_every_file_and_only_those() {
    let tree = Tree::amd();
    tree.put("bus/usb/devices/1-1/power/control", "on\n");
    tree.put("bus/usb/devices/1-2/power/control", "on\n");
    let kernel = Kernel::at(tree.0.clone());
    assert_eq!(kernel.set_saving(Saving::UsbAutosuspend, true), Ok(2));
    assert_eq!(tree.read("bus/usb/devices/1-1/power/control"), "auto");
    assert_eq!(tree.read("bus/usb/devices/1-2/power/control"), "auto");
    assert_eq!(kernel.set_saving(Saving::UsbAutosuspend, false), Ok(2));
    assert_eq!(tree.read("bus/usb/devices/1-1/power/control"), "on");
    assert_eq!(
        tree.read("devices/system/cpu/cpu0/cpufreq/scaling_governor"),
        "powersave"
    );
}

#[test]
fn a_machine_without_the_files_of_a_saving_refuses_it_and_creates_nothing() {
    let tree = Tree::amd();
    let kernel = Kernel::at(tree.0.clone());
    assert_eq!(
        kernel.set_saving(Saving::SataLinkPower, true),
        Err(ApplyError::Refused(Refusal::NothingToSet))
    );
    assert!(!tree.0.join("class/scsi_host").exists());
}

#[test]
fn a_file_that_cannot_be_written_is_told_and_the_others_are_still_written() {
    let tree = Tree::amd();
    tree.put(
        "class/scsi_host/host0/link_power_management_policy",
        "max_performance\n",
    );
    tree.put(
        "class/scsi_host/host1/link_power_management_policy",
        "max_performance\n",
    );
    let locked = tree
        .0
        .join("class/scsi_host/host0/link_power_management_policy");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o444)).unwrap();
    let kernel = Kernel::at(tree.0.clone());
    let result = kernel.set_saving(Saving::SataLinkPower, true);
    if let Err(ApplyError::Failed(text)) = &result {
        assert!(text.contains("1 not written (1 written)"), "{text}");
        assert_eq!(
            tree.read("class/scsi_host/host1/link_power_management_policy"),
            "med_power_with_dipm"
        );
    } else {
        // Running as root, where permission bits do not stop a write.
        assert_eq!(result, Ok(2));
    }
}

#[test]
fn a_charge_mode_writes_its_values_to_every_battery_and_only_those() {
    let tree = Tree::amd();
    for battery in ["BAT0", "BAT1"] {
        tree.put(&format!("class/power_supply/{battery}/type"), "Battery\n");
        tree.put(
            &format!("class/power_supply/{battery}/charge_control_end_threshold"),
            "100\n",
        );
        tree.put(
            &format!("class/power_supply/{battery}/charge_behaviour"),
            "[auto] inhibit-charge force-discharge\n",
        );
    }
    let kernel = Kernel::at(tree.0.clone());
    assert_eq!(kernel.set_charge(Mode::Limit80), Ok(4));
    assert_eq!(
        tree.read("class/power_supply/BAT0/charge_control_end_threshold"),
        "80"
    );
    assert_eq!(
        tree.read("class/power_supply/BAT1/charge_behaviour"),
        "auto"
    );
    // A file of `/sys` keeps listing what it offers after a write; a plain file does not.
    for battery in ["BAT0", "BAT1"] {
        tree.put(
            &format!("class/power_supply/{battery}/charge_behaviour"),
            "[auto] inhibit-charge force-discharge\n",
        );
    }
    assert_eq!(kernel.set_charge(Mode::Bypass), Ok(2));
    assert_eq!(
        tree.read("class/power_supply/BAT0/charge_behaviour"),
        "inhibit-charge"
    );
    // Bypass leaves the limit as it was.
    assert_eq!(
        tree.read("class/power_supply/BAT0/charge_control_end_threshold"),
        "80"
    );
    assert_eq!(
        tree.read("devices/system/cpu/cpu0/cpufreq/scaling_governor"),
        "powersave"
    );
}

#[test]
fn a_machine_that_cannot_control_the_charge_refuses_and_creates_nothing() {
    let tree = Tree::amd();
    tree.put("class/power_supply/BAT0/type", "Battery\n");
    let kernel = Kernel::at(tree.0.clone());
    assert_eq!(
        kernel.set_charge(Mode::Limit80),
        Err(ApplyError::Refused(Refusal::NothingToSet))
    );
    assert!(
        !tree
            .0
            .join("class/power_supply/BAT0/charge_behaviour")
            .exists()
    );
}
