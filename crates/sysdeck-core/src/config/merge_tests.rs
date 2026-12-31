//! The system-wide default under the user's file: how they merge, and that only the user's
//! file is ever written.

use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf};

use super::{tests::Scratch, *};

pub(super) struct Layers {
    _scratch: Scratch,
    pub(super) base: PathBuf,
    pub(super) store: Store,
}

pub(super) fn layers() -> Layers {
    let scratch = Scratch::new();
    let user = scratch.store();
    let root = user.path().parent().unwrap().parent().unwrap().to_owned();
    let base = root.join("etc-sysdeck/config.toml");
    fs::create_dir_all(base.parent().unwrap()).unwrap();
    let store = user.with_base(base.clone());
    Layers {
        _scratch: scratch,
        base,
        store,
    }
}

pub(super) fn put(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

pub(super) fn user_text(layers: &Layers) -> String {
    fs::read_to_string(layers.store.path()).unwrap_or_default()
}

#[test]
fn the_default_under_the_user_file_is_told_and_a_lone_file_has_none() {
    let l = layers();
    assert_eq!(l.store.base(), Some(l.base.as_path()));
    assert_eq!(Store::at(l.base.clone()).base(), None);
}

#[test]
fn the_default_is_what_is_shown_when_the_user_has_no_file() {
    let l = layers();
    put(
        &l.base,
        "profile = \"night\"\nfolded = true\ndisabled = [\"vpn\"]\n",
    );
    let loaded = l.store.load();
    assert_eq!(loaded.config.profile.as_deref(), Some("night"));
    assert!(loaded.config.folded);
    assert_eq!(loaded.config.disabled, ["vpn"]);
    assert_eq!((loaded.problem, loaded.base_problem), (None, None));
}

#[test]
fn a_key_of_the_user_wins_whole_and_a_key_that_is_not_there_is_the_defaults() {
    let l = layers();
    put(
        &l.base,
        "profile = \"night\"\nfolded = true\ndisabled = [\"vpn\", \"wifi\"]\npinned_apps = [\"a.desktop\"]\n",
    );
    put(l.store.path(), "disabled = [\"bt\"]\nprofile = \"day\"\n");
    let config = l.store.load().config;
    assert_eq!(config.profile.as_deref(), Some("day"));
    assert_eq!(
        config.disabled,
        ["bt"],
        "a list is the user's, never joined"
    );
    assert!(config.folded, "a key the user did not set is the default's");
    assert_eq!(config.pinned_apps, ["a.desktop"]);
}

#[test]
fn a_table_of_the_user_is_not_mixed_with_the_one_of_the_default() {
    let l = layers();
    put(
        &l.base,
        "[bar_tray]\noverlay_percent = 30\nposition = \"left\"\n",
    );
    put(l.store.path(), "[bar_tray]\nposition = \"center\"\n");
    let tray = l.store.load().config.bar_tray;
    assert_eq!(tray.position().key(), "center");
    assert_eq!(tray.overlay(), crate::bar_tray::DEFAULT_OVERLAY_PERCENT);
}

#[test]
fn an_empty_list_of_the_user_hides_the_one_of_the_default() {
    let l = layers();
    put(&l.base, "pinned_apps = [\"a.desktop\"]\n");
    put(l.store.path(), "pinned_apps = []\n");
    assert!(l.store.load().config.pinned_apps.is_empty());
}

#[test]
fn a_broken_file_of_the_user_keeps_the_default_and_says_why() {
    let l = layers();
    put(&l.base, "profile = \"night\"\n");
    put(l.store.path(), "profile = [");
    let loaded = l.store.load();
    assert_eq!(loaded.config.profile.as_deref(), Some("night"));
    assert!(loaded.problem.is_some());
    assert_eq!(loaded.base_problem, None);
}

#[test]
fn a_wrong_type_in_the_user_file_costs_the_whole_user_file_not_the_default() {
    let l = layers();
    put(&l.base, "folded = true\n");
    put(l.store.path(), "profile = \"day\"\nfolded = \"yes\"\n");
    let loaded = l.store.load();
    assert!(loaded.problem.is_some());
    assert_eq!(loaded.config.profile, None);
    assert!(loaded.config.folded);
}

#[test]
fn a_missing_default_is_nothing_wrong() {
    let l = layers();
    put(l.store.path(), "folded = true\n");
    let loaded = l.store.load();
    assert!(loaded.config.folded);
    assert_eq!((loaded.problem, loaded.base_problem), (None, None));
}

#[test]
fn a_default_that_cannot_be_read_is_ignored_and_told() {
    let l = layers();
    put(&l.base, "folded = true\n");
    put(l.store.path(), "profile = \"day\"\n");
    fs::set_permissions(&l.base, fs::Permissions::from_mode(0o000)).unwrap();
    let loaded = l.store.load();
    fs::set_permissions(&l.base, fs::Permissions::from_mode(0o600)).unwrap();
    assert!(loaded.base_problem.is_some());
    assert_eq!(loaded.problem, None);
    assert!(!loaded.config.folded);
    assert_eq!(loaded.config.profile.as_deref(), Some("day"));
}

#[test]
fn a_hostile_default_is_bounded_and_checked_like_the_user_file() {
    let l = layers();
    let huge = format!("# {}\n", "x".repeat(MAX_BYTES as usize));
    for hostile in [huge.as_str(), "\u{0}\u{1}not toml", "folded = 3\n"] {
        put(&l.base, hostile);
        let loaded = l.store.load();
        assert!(loaded.base_problem.is_some(), "{hostile:.20}");
        assert_eq!(loaded.config, Config::default());
    }
    fs::remove_file(&l.base).unwrap();
    fs::create_dir(&l.base).unwrap();
    assert!(l.store.load().base_problem.unwrap().contains("regular"));
}

#[test]
fn the_values_of_a_hostile_default_are_dropped_one_by_one() {
    let l = layers();
    let many: Vec<String> = (0..200).map(|n| format!("\"m{n}\"")).collect();
    put(
        &l.base,
        &format!(
            "profile = \"NOT AN ID\"\ndisabled = [\"settings\", \"ok\", {}]\n[bar_tray]\noverlay_percent = 9000\n",
            many.join(", ")
        ),
    );
    let config = l.store.load().config;
    assert_eq!(config.profile, None);
    assert!(!config.disabled.iter().any(|id| id == "settings"));
    assert!(config.disabled.len() <= 64);
    assert_eq!(
        config.bar_tray.overlay(),
        crate::bar_tray::DEFAULT_OVERLAY_PERCENT
    );
}

#[test]
fn a_pipe_where_the_default_should_be_is_refused_and_does_not_block() {
    let l = layers();
    rustix::fs::mknodat(
        rustix::fs::CWD,
        &l.base,
        rustix::fs::FileType::Fifo,
        rustix::fs::Mode::from_raw_mode(0o600),
        0,
    )
    .unwrap();
    assert!(l.store.load().base_problem.is_some());
}
