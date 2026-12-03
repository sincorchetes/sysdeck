use super::*;

fn words(list: &[&str]) -> Vec<String> {
    list.iter().map(|w| (*w).to_owned()).collect()
}

/// A modern AMD or Intel machine: EPP, boost and a platform profile.
fn epp() -> Available {
    Available {
        governors: words(&["performance", "powersave"]),
        preferences: words(&[
            "default",
            "performance",
            "balance_performance",
            "balance_power",
            "power",
        ]),
        platform: words(&["low-power", "balanced", "performance"]),
        boost: true,
    }
}

const DESKTOP: Supply = Supply {
    machine: Machine::Desktop,
    on_battery: false,
};
const LAPTOP_AC: Supply = Supply {
    machine: Machine::Laptop,
    on_battery: false,
};
const LAPTOP_BATTERY: Supply = Supply {
    machine: Machine::Laptop,
    on_battery: true,
};

fn value(writes: &[Write], setting: Setting) -> Option<&str> {
    writes
        .iter()
        .find(|w| w.setting == setting)
        .map(|w| w.value.as_str())
}

#[test]
fn every_profile_has_its_own_key_that_reads_back() {
    for profile in Profile::ALL {
        assert_eq!(Profile::from_key(profile.key()), Some(profile));
    }
    assert_eq!(Profile::from_key("turbo"), None);
    assert_eq!(Profile::from_key("Balanced"), None);
}

#[test]
fn full_performance_sets_everything_to_the_top() {
    let writes = plan(Profile::FullPerformance, DESKTOP, &epp()).unwrap();
    assert_eq!(value(&writes, Setting::Governor), Some("performance"));
    assert_eq!(value(&writes, Setting::Preference), Some("performance"));
    assert_eq!(value(&writes, Setting::Boost), Some("on"));
    assert_eq!(value(&writes, Setting::Platform), Some("performance"));
}

#[test]
fn power_save_goes_to_the_bottom_and_turns_boost_off() {
    let writes = plan(Profile::PowerSave, DESKTOP, &epp()).unwrap();
    assert_eq!(value(&writes, Setting::Governor), Some("powersave"));
    assert_eq!(value(&writes, Setting::Preference), Some("power"));
    assert_eq!(value(&writes, Setting::Boost), Some("off"));
    assert_eq!(value(&writes, Setting::Platform), Some("low-power"));
}

#[test]
fn with_epp_the_middle_profiles_use_powersave_and_differ_by_their_preference() {
    let performance = plan(Profile::Performance, DESKTOP, &epp()).unwrap();
    let balanced = plan(Profile::Balanced, DESKTOP, &epp()).unwrap();
    assert_eq!(value(&performance, Setting::Governor), Some("powersave"));
    assert_eq!(
        value(&performance, Setting::Preference),
        Some("balance_performance")
    );
    assert_eq!(value(&balanced, Setting::Preference), Some("default"));
    assert_eq!(value(&balanced, Setting::Platform), Some("balanced"));
}

#[test]
fn without_epp_the_governor_does_the_work_and_what_is_not_offered_is_left_alone() {
    let legacy = Available {
        governors: words(&["ondemand", "schedutil", "performance", "powersave"]),
        ..Available::default()
    };
    let writes = plan(Profile::Balanced, DESKTOP, &legacy).unwrap();
    assert_eq!(value(&writes, Setting::Governor), Some("schedutil"));
    for left_alone in [Setting::Preference, Setting::Boost, Setting::Platform] {
        assert_eq!(value(&writes, left_alone), None);
    }
}

#[test]
fn a_value_is_only_ever_one_the_kernel_offered() {
    let odd = Available {
        governors: words(&["userspace"]),
        preferences: words(&["weird"]),
        platform: words(&["strange"]),
        boost: false,
    };
    assert_eq!(
        plan(Profile::Balanced, DESKTOP, &odd),
        Err(Refusal::NothingToSet)
    );
    for profile in Profile::ALL {
        for write in plan(profile, DESKTOP, &epp()).unwrap() {
            let ok = match write.setting {
                Setting::Governor => epp().governors.contains(&write.value),
                Setting::Preference => epp().preferences.contains(&write.value),
                Setting::Platform => epp().platform.contains(&write.value),
                Setting::Boost => matches!(write.value.as_str(), "on" | "off"),
            };
            assert!(ok, "{profile:?}: {write:?}");
        }
    }
}

#[test]
fn a_laptop_on_its_battery_takes_no_full_performance_and_gets_no_boost_from_performance() {
    assert_eq!(
        plan(Profile::FullPerformance, LAPTOP_BATTERY, &epp()),
        Err(Refusal::NeedsMains)
    );
    assert!(plan(Profile::FullPerformance, LAPTOP_AC, &epp()).is_ok());
    assert!(plan(Profile::FullPerformance, DESKTOP, &epp()).is_ok());
    let on_battery = plan(Profile::Performance, LAPTOP_BATTERY, &epp()).unwrap();
    assert_eq!(value(&on_battery, Setting::Boost), Some("off"));
    let on_mains = plan(Profile::Performance, LAPTOP_AC, &epp()).unwrap();
    assert_eq!(value(&on_mains, Setting::Boost), Some("on"));
    let balanced = plan(Profile::Balanced, LAPTOP_BATTERY, &epp()).unwrap();
    assert_eq!(value(&balanced, Setting::Boost), Some("on"));
}

fn current_of(supply: Supply, profile: Profile) -> Current {
    let mut now = Current::default();
    for w in plan(profile, supply, &epp()).unwrap() {
        match w.setting {
            Setting::Governor => now.governor = Some(w.value),
            Setting::Preference => now.preference = Some(w.value),
            Setting::Boost => now.boost = Some(w.value == "on"),
            Setting::Platform => now.platform = Some(w.value),
        }
    }
    now
}

#[test]
fn what_is_in_use_is_told_from_what_is_set() {
    for profile in Profile::ALL {
        assert_eq!(
            detect(DESKTOP, &epp(), &current_of(DESKTOP, profile)),
            Some(profile)
        );
    }
}

#[test]
fn a_mix_of_settings_is_no_profile_and_nothing_known_is_none() {
    let mut mixed = current_of(DESKTOP, Profile::PowerSave);
    mixed.boost = Some(true);
    assert_eq!(detect(DESKTOP, &epp(), &mixed), None);
    assert_eq!(detect(DESKTOP, &epp(), &Current::default()), None);
}

#[test]
fn a_laptop_wants_full_performance_on_the_mains_and_balanced_on_its_battery() {
    assert_eq!(auto_profile(LAPTOP_AC), Some(Profile::FullPerformance));
    let on_battery = Supply {
        machine: Machine::Laptop,
        on_battery: true,
    };
    assert_eq!(auto_profile(on_battery), Some(Profile::Balanced));
    assert_eq!(auto_profile(DESKTOP), None);
    // What it asks for on the battery is something the machine takes there.
    assert!(plan(Profile::Balanced, on_battery, &epp()).is_ok());
}
