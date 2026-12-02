use std::{
    fs,
    sync::atomic::{AtomicU32, Ordering},
};

use super::*;

struct Tree(PathBuf);

impl Tree {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let root = std::env::temp_dir().join(format!(
            "sysdeck-power-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&root).unwrap();
        Self(root)
    }

    fn put(&self, path: &str, text: &str) {
        let file = self.0.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }

    /// A machine with amd-pstate: two processors with EPP, boost and the class of platform profiles.
    fn amd() -> Self {
        let tree = Self::new();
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
}

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn what_the_kernel_offers_is_read_from_the_first_processor_and_the_platform() {
    let tree = Tree::amd();
    let offered = available(&tree.0);
    assert_eq!(offered.governors, ["performance", "powersave"]);
    assert!(offered.preferences.contains(&"balance_power".to_owned()));
    assert_eq!(offered.platform, ["low-power", "balanced", "performance"]);
    assert!(offered.boost);
}

#[test]
fn what_is_set_now_is_read_and_boost_is_told_whichever_way_the_file_reads() {
    let tree = Tree::amd();
    let now = current(&tree.0);
    assert_eq!(now.governor.as_deref(), Some("powersave"));
    assert_eq!(now.preference.as_deref(), Some("balance_performance"));
    assert_eq!(
        (now.boost, now.platform.as_deref()),
        (Some(true), Some("balanced"))
    );
    let intel = Tree::new();
    intel.put(
        "devices/system/cpu/cpu0/cpufreq/scaling_governor",
        "powersave",
    );
    intel.put("devices/system/cpu/intel_pstate/no_turbo", "1\n");
    assert_eq!(
        current(&intel.0).boost,
        Some(false),
        "no_turbo 1 is boost off"
    );
    intel.put("devices/system/cpu/intel_pstate/no_turbo", "0\n");
    assert_eq!(current(&intel.0).boost, Some(true));
}

#[test]
fn the_old_platform_profile_file_is_used_when_there_is_no_class() {
    let tree = Tree::new();
    tree.put("firmware/acpi/platform_profile", "quiet\n");
    tree.put(
        "firmware/acpi/platform_profile_choices",
        "quiet balanced performance\n",
    );
    assert_eq!(current(&tree.0).platform.as_deref(), Some("quiet"));
    assert_eq!(
        available(&tree.0).platform,
        ["quiet", "balanced", "performance"]
    );
    assert_eq!(
        targets(&tree.0, Setting::Platform)[0].path,
        tree.0.join("firmware/acpi/platform_profile")
    );
}

#[test]
fn the_files_a_profile_may_write_are_the_ones_that_exist_one_per_processor() {
    let tree = Tree::amd();
    let governors = targets(&tree.0, Setting::Governor);
    assert_eq!(governors.len(), 2);
    assert!(governors[0].path.ends_with("cpu0/cpufreq/scaling_governor"));
    assert_eq!(targets(&tree.0, Setting::Preference).len(), 2);
    assert_eq!(targets(&tree.0, Setting::Boost).len(), 1);
    let bare = Tree::new();
    for setting in [
        Setting::Governor,
        Setting::Preference,
        Setting::Boost,
        Setting::Platform,
    ] {
        assert!(targets(&bare.0, setting).is_empty());
    }
    assert!(
        targets(&Tree::new().0, Setting::Boost)
            .iter()
            .all(|t| !t.inverted)
    );
}

#[test]
fn a_value_that_is_not_one_plain_word_is_left_out() {
    let tree = Tree::new();
    tree.put(
        "devices/system/cpu/cpu0/cpufreq/scaling_governor",
        "power\u{1b}[2J",
    );
    tree.put(
        "devices/system/cpu/cpu0/cpufreq/scaling_available_governors",
        "ok bad/word also_ok x\u{7}y\n",
    );
    assert_eq!(current(&tree.0).governor, None);
    assert_eq!(available(&tree.0).governors, ["ok", "also_ok"]);
}

#[test]
fn a_machine_with_no_power_supplies_and_a_desktop_chassis_is_a_desktop() {
    let tree = Tree::new();
    tree.put("class/dmi/id/chassis_type", "3\n");
    let desktop = supply(&tree.0);
    assert_eq!(
        (desktop.machine, desktop.on_battery),
        (Machine::Desktop, false)
    );
}

#[test]
fn a_battery_makes_a_laptop_and_discharging_with_no_mains_is_on_battery() {
    let tree = Tree::new();
    tree.put("class/power_supply/BAT0/type", "Battery\n");
    tree.put("class/power_supply/BAT0/status", "Discharging\n");
    tree.put("class/power_supply/AC/type", "Mains\n");
    tree.put("class/power_supply/AC/online", "0\n");
    let on_battery = supply(&tree.0);
    assert_eq!(
        (on_battery.machine, on_battery.on_battery),
        (Machine::Laptop, true)
    );
    tree.put("class/power_supply/AC/online", "1\n");
    assert!(!supply(&tree.0).on_battery, "the mains is online");
}

#[test]
fn a_portable_chassis_is_a_laptop_even_with_no_battery_to_read() {
    let tree = Tree::new();
    tree.put("class/dmi/id/chassis_type", "10\n");
    assert_eq!(supply(&tree.0).machine, Machine::Laptop);
}
