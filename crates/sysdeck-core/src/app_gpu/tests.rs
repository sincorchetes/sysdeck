use super::*;

const AMD: &str = "0000:73:00.0";

#[test]
fn a_card_is_chosen_for_an_application_and_forgotten() {
    let mut chosen = AppGpu::default();
    assert!(chosen.is_unset());
    chosen.set(&desktop_key("firefox.desktop"), Some(AMD));
    chosen.set(&favorite_key("Blender"), Some("0000:01:00.0"));
    assert_eq!(chosen.get("desktop:firefox.desktop"), Some(AMD));
    assert_eq!(chosen.get("favorite:Blender"), Some("0000:01:00.0"));
    assert!(!chosen.is_unset());
    chosen.set("desktop:firefox.desktop", None);
    assert_eq!(chosen.get("desktop:firefox.desktop"), None);
    chosen.set("desktop:never.desktop", None);
}

#[test]
fn what_is_not_a_key_or_an_address_is_not_taken() {
    let mut chosen = AppGpu::default();
    for key in [
        "",
        "firefox.desktop",
        "desktop:",
        "desktop:a b",
        "favorite:",
        "other:x",
    ] {
        chosen.set(key, Some(AMD));
    }
    chosen.set("desktop:a.desktop", Some("FOO=bar"));
    chosen.set("desktop:a.desktop", Some("0000:73:00.0 "));
    assert!(chosen.is_unset());
}

#[test]
fn only_so_many_applications_have_a_card() {
    let mut chosen = AppGpu::default();
    for n in 0..=MAX_ENTRIES {
        chosen.set(&format!("favorite:App{n}"), Some(AMD));
    }
    assert_eq!(chosen.0.len(), MAX_ENTRIES);
    assert_eq!(chosen.get(&format!("favorite:App{MAX_ENTRIES}")), None);
    chosen.set("favorite:App0", Some("0000:01:00.0"));
    assert_eq!(
        chosen.get("favorite:App0"),
        Some("0000:01:00.0"),
        "one that is there changes"
    );
}

#[test]
fn a_file_with_bad_entries_keeps_only_the_good_ones() {
    let text = "\"desktop:a.desktop\" = \"0000:73:00.0\"\n\"junk\" = \"0000:73:00.0\"\n\"favorite:B\" = \"nope\"\n";
    let chosen: AppGpu = toml::from_str(text).unwrap();
    let chosen = chosen.sanitized();
    assert_eq!(chosen.0.len(), 1);
    assert_eq!(chosen.get("desktop:a.desktop"), Some(AMD));
}
