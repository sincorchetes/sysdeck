use std::{
    fs,
    os::unix::fs::PermissionsExt,
    sync::atomic::{AtomicU32, Ordering},
};

use super::*;

pub(super) struct Scratch(PathBuf);

impl Scratch {
    pub(super) fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let path = std::env::temp_dir().join(format!(
            "sysdeck-config-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    pub(super) fn store(&self) -> Store {
        Store::at(self.0.join("sysdeck/config.toml"))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn there_is_no_file_at_first_and_that_is_not_a_problem() {
    let loaded = Scratch::new().store().load();
    assert_eq!(loaded.config, Config::default());
    assert_eq!(loaded.problem, None);
}

#[test]
fn what_is_saved_is_read_back_and_the_file_is_private() {
    let scratch = Scratch::new();
    let store = scratch.store();
    store
        .update(|c| {
            c.profile = Some("latte".into());
            c.ascii_icons = Some(true);
            c.folded = true;
            c.set_enabled("firewall", false);
        })
        .unwrap();
    let loaded = store.load();
    assert_eq!(loaded.problem, None);
    assert_eq!(loaded.config.profile.as_deref(), Some("latte"));
    assert_eq!(loaded.config.ascii_icons, Some(true));
    assert!(loaded.config.folded);
    assert!(!loaded.config.is_enabled("firewall") && loaded.config.is_enabled("wifi"));
    let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(store.path()), 0o600);
    assert_eq!(mode(store.path().parent().unwrap()), 0o700);
}

#[test]
fn an_update_keeps_what_another_writer_saved() {
    let scratch = Scratch::new();
    let store = scratch.store();
    store.update(|c| c.set_enabled("vpn", false)).unwrap();
    store.update(|c| c.folded = true).unwrap();
    let config = store.load().config;
    assert!(config.folded && !config.is_enabled("vpn"));
}

#[test]
fn a_file_that_cannot_be_understood_is_the_defaults_and_is_kept_when_replaced() {
    let scratch = Scratch::new();
    let store = scratch.store();
    fs::create_dir_all(store.path().parent().unwrap()).unwrap();
    fs::write(store.path(), "folded = [oops").unwrap();
    let loaded = store.load();
    assert_eq!(loaded.config, Config::default());
    assert!(loaded.problem.is_some());
    store.update(|c| c.folded = true).unwrap();
    assert!(store.load().problem.is_none());
    let kept = store.path().with_extension("toml.broken");
    assert_eq!(fs::read_to_string(kept).unwrap(), "folded = [oops");
}

#[test]
fn a_file_that_is_too_long_or_not_a_file_is_refused_before_it_is_parsed() {
    let scratch = Scratch::new();
    let store = scratch.store();
    fs::create_dir_all(store.path().parent().unwrap()).unwrap();
    fs::write(
        store.path(),
        "#".repeat(usize::try_from(MAX_BYTES).unwrap() + 1),
    )
    .unwrap();
    assert!(store.load().problem.unwrap().contains("longer"));
    fs::remove_file(store.path()).unwrap();
    fs::create_dir(store.path()).unwrap();
    assert!(store.load().problem.is_some());
}

#[test]
fn values_that_cannot_be_right_are_dropped_and_the_rest_is_kept() {
    let scratch = Scratch::new();
    let store = scratch.store();
    fs::create_dir_all(store.path().parent().unwrap()).unwrap();
    fs::write(
        store.path(),
        "profile = \"Not A Key!\"\nfolded = true\nunknown = 3\ndisabled = [\"wifi\", \"WiFi\", \"settings\", \"wifi\", \"\", \"a/b\"]\n",
    )
    .unwrap();
    let config = store.load().config;
    assert_eq!(config.profile, None);
    assert!(config.folded);
    assert_eq!(config.disabled, ["wifi"]);
}

#[test]
fn the_settings_module_cannot_be_turned_off() {
    let mut config = Config::default();
    config.set_enabled(SETTINGS_ID, false);
    assert!(config.is_enabled(SETTINGS_ID));
}

#[test]
fn turning_a_module_off_twice_or_on_again_leaves_one_clean_list() {
    let mut config = Config::default();
    config.set_enabled("b", false);
    config.set_enabled("a", false);
    config.set_enabled("b", false);
    assert_eq!(config.disabled, ["a", "b"]);
    config.set_enabled("a", true);
    assert_eq!(config.disabled, ["b"]);
}

#[test]
fn only_so_many_modules_can_be_listed_as_off() {
    let mut config = Config::default();
    for n in 0..100 {
        config.set_enabled(&format!("m{n:03}"), false);
    }
    assert_eq!(config.disabled.len(), MAX_DISABLED);
}

#[test]
fn a_link_to_the_file_is_followed_so_a_dotfile_manager_keeps_its_link() {
    let scratch = Scratch::new();
    let real = scratch.0.join("dotfiles/config.toml");
    fs::create_dir_all(real.parent().unwrap()).unwrap();
    fs::write(&real, "folded = false\n").unwrap();
    let store = scratch.store();
    fs::create_dir_all(store.path().parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(&real, store.path()).unwrap();
    store.update(|c| c.folded = true).unwrap();
    assert!(fs::symlink_metadata(store.path()).unwrap().is_symlink());
    assert!(fs::read_to_string(&real).unwrap().contains("folded = true"));
}

#[test]
fn power_profiles_are_saved_replaced_deleted_and_kept_by_another_writer() {
    use crate::user_profile::{SaveError, UserProfile};
    let profile = |name: &str| UserProfile {
        name: name.into(),
        system: Some("balanced".into()),
        ..UserProfile::default()
    };
    let mut config = Config::default();
    config.save_power_profile(None, profile("Travel")).unwrap();
    config.save_power_profile(None, profile("Desk")).unwrap();
    assert_eq!(
        config.save_power_profile(None, profile("Desk")),
        Err(SaveError::Taken)
    );
    config
        .save_power_profile(Some("Travel"), profile("Trip"))
        .unwrap();
    let names: Vec<_> = config
        .power_profiles
        .iter()
        .map(|p| p.name.as_str())
        .collect();
    assert_eq!(names, ["Trip", "Desk"]);
    config.delete_power_profile("Desk");
    assert_eq!(config.power_profiles.len(), 1);
}

#[test]
fn power_profiles_survive_a_round_trip_and_another_writers_update() {
    use crate::user_profile::UserProfile;
    let dir = std::env::temp_dir().join(format!("sysdeck-profiles-{}", std::process::id()));
    let store = Store::at(dir.join("config.toml"));
    let profile = UserProfile {
        name: "Travel".into(),
        charge: Some("limit-80".into()),
        usb_autosuspend: Some(true),
        ..UserProfile::default()
    };
    store
        .update(|c| c.save_power_profile(None, profile.clone()).unwrap())
        .unwrap();
    store.update(|c| c.folded = true).unwrap();
    assert_eq!(store.load().config.power_profiles, [profile]);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_file_with_bad_power_profiles_keeps_the_good_ones() {
    let dir = std::env::temp_dir().join(format!("sysdeck-badprof-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("config.toml");
    std::fs::write(
        &path,
        "[[power_profiles]]\nname = \"Good\"\nsystem = \"balanced\"\n\n\
         [[power_profiles]]\nname = \"\"\nsystem = \"balanced\"\n\n\
         [[power_profiles]]\nname = \"Odd\"\ncharge = \"force-discharge\"\n",
    )
    .unwrap();
    let loaded = Store::at(path).load();
    assert!(loaded.problem.is_none());
    let names: Vec<_> = loaded
        .config
        .power_profiles
        .iter()
        .map(|p| p.name.as_str())
        .collect();
    assert_eq!(names, ["Good"]);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_lid_and_idle_choices_are_kept_and_checked() {
    let scratch = Scratch::new();
    let store = scratch.store();

    store
        .update(|config| {
            config.session_power.battery.lid = Some("suspend".to_owned());
            config.session_power.mains.lock_minutes = Some(10);
            config.session_power.mains.idle = Some("explode".to_owned());
        })
        .unwrap();

    let kept = store.load().config.session_power;
    assert_eq!(kept.battery.lid.as_deref(), Some("suspend"));
    assert_eq!(kept.mains.lock_minutes, Some(10));
    assert_eq!(kept.mains.idle, None);
}

#[test]
fn the_size_of_the_overlay_of_the_tray_is_kept_checked_and_not_written_when_unset() {
    let scratch = Scratch::new();
    let store = scratch.store();

    store
        .update(|config| config.bar_tray.overlay_percent = Some(35))
        .unwrap();
    assert_eq!(store.load().config.bar_tray.overlay(), 35);

    store
        .update(|config| config.bar_tray.overlay_percent = Some(250))
        .unwrap();
    assert_eq!(store.load().config.bar_tray.overlay_percent, None);
    let text = std::fs::read_to_string(store.path()).unwrap();
    assert!(!text.contains("bar_tray"), "{text}");
}

#[test]
fn the_indicators_of_the_bar_are_kept_and_a_wrong_place_is_dropped() {
    use crate::bar_indicators::Indicator;
    let scratch = Scratch::new();
    let store = scratch.store();

    store
        .update(|config| {
            config.bar_indicators.set(Indicator::Wifi, false);
            config.bar_indicators.place = Some("middle".to_owned());
        })
        .unwrap();
    let loaded = store.load().config;
    assert!(!loaded.bar_indicators.is_on(Indicator::Wifi));
    assert!(loaded.bar_indicators.is_on(Indicator::Sound));
    assert_eq!(loaded.bar_indicators.place, None);
}

#[test]
fn the_clipboard_choices_are_kept_and_a_wrong_number_is_dropped() {
    let scratch = Scratch::new();
    let store = scratch.store();
    store
        .update(|config| {
            config.clipboard.shown = Some(15);
            config.clipboard.entries = Some(5000);
        })
        .unwrap();
    let loaded = store.load().config.clipboard;
    assert_eq!((loaded.shown(), loaded.entries), (15, None));
}
