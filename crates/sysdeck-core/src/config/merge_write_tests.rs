//! What a change writes into the files when a system-wide default is under the user's.

use std::{fs, os::unix::fs::PermissionsExt};

use super::{
    file::ATTEMPTS,
    merge_tests::{layers, put, user_text},
    *,
};

#[test]
fn a_change_writes_only_what_changed_and_never_the_default() {
    let l = layers();
    put(
        &l.base,
        "profile = \"night\"\nfolded = true\npinned_apps = [\"a.desktop\"]\n",
    );
    let before = fs::read(&l.base).unwrap();
    l.store.update(|c| c.auto_power = Some(false)).unwrap();
    assert_eq!(user_text(&l).trim(), "auto_power = false");
    let loaded = l.store.load();
    assert_eq!(loaded.config.profile.as_deref(), Some("night"));
    assert_eq!(loaded.config.auto_power, Some(false));
    assert_eq!(fs::read(&l.base).unwrap(), before);
    assert!(!l.base.with_extension("toml.broken").exists());
}

#[test]
fn the_user_file_keeps_its_own_keys_and_a_change_of_a_default_key_is_written_whole() {
    let l = layers();
    put(&l.base, "disabled = [\"vpn\"]\nfolded = true\n");
    put(l.store.path(), "profile = \"day\"\n");
    l.store.update(|c| c.set_enabled("wifi", false)).unwrap();
    let text = user_text(&l);
    assert!(text.contains("profile = \"day\""), "{text}");
    assert!(text.contains("disabled = [\"vpn\", \"wifi\"]"), "{text}");
    assert!(!text.contains("folded"), "{text}");
}

#[test]
fn what_the_user_empties_stays_empty_over_the_default() {
    let l = layers();
    put(&l.base, "pinned_apps = [\"a.desktop\"]\n");
    l.store.update(|c| c.pinned_apps.clear()).unwrap();
    assert!(user_text(&l).contains("pinned_apps = []"));
    assert!(l.store.load().config.pinned_apps.is_empty());
}

#[test]
fn a_change_that_changes_nothing_copies_nothing() {
    let l = layers();
    put(&l.base, "profile = \"night\"\nfolded = true\n");
    l.store.update(|_| {}).unwrap();
    assert_eq!(user_text(&l).trim(), "");
}

#[test]
fn a_broken_user_file_is_kept_aside_and_replaced_over_the_default() {
    let l = layers();
    put(&l.base, "profile = \"night\"\n");
    put(l.store.path(), "oops [");
    l.store.update(|c| c.folded = true).unwrap();
    let kept = l.store.path().with_extension("toml.broken");
    assert_eq!(fs::read_to_string(kept).unwrap(), "oops [");
    assert_eq!(user_text(&l).trim(), "folded = true");
}

#[test]
fn a_user_file_that_links_into_a_read_only_place_is_replaced_not_written_through() {
    let l = layers();
    let root = l.base.parent().unwrap().to_owned();
    let target = root.join("static.toml");
    put(&target, "profile = \"night\"\n");
    fs::create_dir_all(l.store.path().parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(&target, l.store.path()).unwrap();
    let store = l.store.clone().with_read_only_roots(vec![root]);
    store.update(|c| c.folded = true).unwrap();
    assert_eq!(
        fs::read_to_string(&target).unwrap(),
        "profile = \"night\"\n"
    );
    assert!(!fs::symlink_metadata(store.path()).unwrap().is_symlink());
    let mode = fs::metadata(store.path()).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
    let config = store.load().config;
    assert!(config.folded);
    assert_eq!(config.profile.as_deref(), Some("night"));
}

#[test]
fn a_user_file_that_links_to_a_file_of_the_user_keeps_its_link() {
    let l = layers();
    let target = l.base.parent().unwrap().join("dotfiles/config.toml");
    put(&target, "profile = \"day\"\n");
    fs::create_dir_all(l.store.path().parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(&target, l.store.path()).unwrap();
    l.store.update(|c| c.folded = true).unwrap();
    assert!(fs::symlink_metadata(l.store.path()).unwrap().is_symlink());
    assert!(
        fs::read_to_string(&target)
            .unwrap()
            .contains("folded = true")
    );
}

#[test]
fn another_writer_between_the_read_and_the_write_is_met_again_with_a_default_under() {
    let l = layers();
    put(&l.base, "folded = true\n");
    let mut tries = 0;
    l.store
        .update_observed(
            |c| {
                tries += 1;
                c.set_enabled("vpn", false);
            },
            |attempt| {
                if attempt == 0 {
                    put(l.store.path(), "disabled = [\"wifi\"]\n");
                }
            },
        )
        .unwrap();
    assert_eq!(tries, 2);
    assert_eq!(l.store.load().config.disabled, ["vpn", "wifi"]);
    assert!(l.store.load().config.folded);
}

#[test]
fn a_file_that_never_stops_changing_is_still_an_error_with_a_default_under() {
    let l = layers();
    put(&l.base, "folded = true\n");
    let mut tries = 0;
    let result = l.store.update_observed(
        |_| tries += 1,
        |n| put(l.store.path(), &format!("profile = \"p{n}\"\n")),
    );
    assert_eq!(result.unwrap_err().kind(), io::ErrorKind::WouldBlock);
    assert_eq!(tries, ATTEMPTS);
}

#[test]
fn writers_that_take_turns_never_undo_each_other_over_a_default() {
    let l = layers();
    put(&l.base, "disabled = [\"zz\"]\n");
    let store = std::sync::Arc::new(l.store.clone());
    let ids = ["a", "b", "c", "d", "e", "f"];
    let workers: Vec<_> = ids
        .iter()
        .map(|&id| {
            let store = std::sync::Arc::clone(&store);
            std::thread::spawn(move || store.update(|c| c.set_enabled(id, false)).unwrap())
        })
        .collect();
    for worker in workers {
        worker.join().unwrap();
    }
    assert_eq!(
        store.load().config.disabled,
        ["a", "b", "c", "d", "e", "f", "zz"]
    );
}

#[test]
fn a_table_that_is_emptied_stays_an_empty_table_over_the_default() {
    let l = layers();
    put(
        &l.base,
        "[app_gpu]\n\"desktop:a.desktop\" = \"0000:01:00.0\"\n",
    );
    l.store.update(|c| c.app_gpu = Default::default()).unwrap();
    assert!(user_text(&l).contains("[app_gpu]"));
    assert!(l.store.load().config.app_gpu.is_unset());
}

#[test]
fn a_value_that_the_checks_drop_is_not_kept_to_hide_the_default() {
    let l = layers();
    put(&l.base, "profile = \"night\"\n");
    put(l.store.path(), "profile = \"NOT AN ID\"\n");
    l.store.update(|c| c.folded = true).unwrap();
    assert_eq!(user_text(&l).trim(), "folded = true");
    assert_eq!(l.store.load().config.profile.as_deref(), Some("night"));
}

#[test]
fn the_store_of_the_user_has_the_system_wide_default_under_it() {
    assert_eq!(SYSTEM_DEFAULT, "/etc/sysdeck/config.toml");
    assert!(Store::at(PathBuf::from("/x/config.toml")).base.is_none());
    if std::env::var_os("HOME").is_some() || std::env::var_os("XDG_CONFIG_HOME").is_some() {
        let store = Store::of_user().expect("a home to put it in");
        assert_eq!(store.base.as_deref(), Some(Path::new(SYSTEM_DEFAULT)));
        assert!(store.path().ends_with("sysdeck/config.toml"));
    }
}
