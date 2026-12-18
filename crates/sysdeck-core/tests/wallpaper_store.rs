//! The wallpaper table through the real store: what the Settings panel writes is what the
//! service of the wallpaper reads, and a wrong value written by hand is dropped on the way.

use std::fs;

use sysdeck_core::config::Store;
use sysdeck_core::wallpaper::{Fit, Kind, Role};
use sysdeck_testutil::TempDir;

fn store_in(folder: &TempDir) -> Store {
    Store::at(folder.path().join("sysdeck/config.toml"))
}

#[test]
fn a_choice_written_is_read_back_and_the_rest_of_the_file_is_kept() {
    let folder = TempDir::new("wallpaper");
    let store = store_in(&folder);
    store
        .update(|config| config.profile = Some("latte".into()))
        .unwrap();
    store
        .update(|config| {
            config.wallpaper.kind = Some("image".into());
            config.wallpaper.image = Some("/p/a.png".into());
            config.wallpaper.fit = Some("tile".into());
            config.wallpaper.colors = Some(vec!["good".into(), "text".into()]);
        })
        .unwrap();
    let config = store.load().config;
    assert_eq!(config.profile.as_deref(), Some("latte"));
    assert_eq!(config.wallpaper.kind(), Kind::Image);
    assert_eq!(config.wallpaper.fit(), Fit::Tile);
    assert_eq!(config.wallpaper.gradient().colors, [Role::Good, Role::Text]);
    let path = config.wallpaper.image_path().unwrap();
    assert_eq!(path.to_str(), Some("/p/a.png"));
}

#[test]
fn a_wrong_value_is_dropped_and_the_table_is_not_written_when_empty() {
    let folder = TempDir::new("wallpaper");
    let store = store_in(&folder);
    store
        .update(|config| {
            config.wallpaper.kind = Some("video".into());
            config.wallpaper.image = Some("../a.png".into());
        })
        .unwrap();
    assert!(store.load().config.wallpaper.is_unset());
    let text = fs::read_to_string(store.path()).unwrap();
    assert!(!text.contains("wallpaper"), "{text}");
}

#[test]
fn a_number_where_a_key_goes_makes_the_file_unusable_and_the_defaults_are_used() {
    let folder = TempDir::new("wallpaper");
    let store = store_in(&folder);
    fs::create_dir_all(store.path().parent().unwrap()).unwrap();
    fs::write(store.path(), "[wallpaper]\nkind = 7\n").unwrap();
    let loaded = store.load();
    assert!(loaded.problem.is_some());
    assert!(loaded.config.wallpaper.is_unset());
}
