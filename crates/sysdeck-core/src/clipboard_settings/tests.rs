use super::*;

#[test]
fn nothing_chosen_is_the_default() {
    let none = ClipboardSettings::default();
    assert!(none.is_unset());
    assert!(none.enabled() && none.images() && !none.paused());
    assert_eq!(none.entries(), DEFAULT_ENTRIES);
    assert_eq!(none.shown(), DEFAULT_SHOWN);
    assert_eq!(none.text_limit_kib(), DEFAULT_TEXT_KIB);
    assert_eq!(none.image_limit_mib(), DEFAULT_IMAGE_MIB);
}

#[test]
fn a_number_outside_its_bounds_is_dropped_and_the_ends_are_kept() {
    let kept = ClipboardSettings {
        entries: Some(10),
        shown: Some(30),
        text_limit_kib: Some(4096),
        image_limit_mib: Some(64),
        ..ClipboardSettings::default()
    }
    .sanitized();
    assert_eq!(kept.entries, Some(10));
    assert_eq!(kept.shown, Some(30));
    assert_eq!(kept.text_limit_kib, Some(4096));
    assert_eq!(kept.image_limit_mib, Some(64));
    let dropped = ClipboardSettings {
        entries: Some(201),
        shown: Some(9),
        text_limit_kib: Some(4097),
        image_limit_mib: Some(0),
        ..ClipboardSettings::default()
    }
    .sanitized();
    assert!(dropped.is_unset());
    let low = ClipboardSettings {
        entries: Some(9),
        shown: Some(31),
        text_limit_kib: Some(0),
        image_limit_mib: Some(65),
        ..ClipboardSettings::default()
    }
    .sanitized();
    assert!(low.is_unset());
}

#[test]
fn the_history_keeps_at_least_what_the_menu_lists() {
    let chosen = ClipboardSettings {
        entries: Some(10),
        shown: Some(20),
        ..ClipboardSettings::default()
    };
    assert_eq!(chosen.entries(), 20);
}

#[test]
fn each_row_goes_up_by_steps_and_goes_back_to_the_first() {
    let at = |entries, shown, text, image| ClipboardSettings {
        entries,
        shown,
        text_limit_kib: text,
        image_limit_mib: image,
        ..ClipboardSettings::default()
    };
    assert_eq!(at(None, None, None, None).next_entries(), 100);
    assert_eq!(at(Some(200), None, None, None).next_entries(), 10);
    assert_eq!(at(Some(30), None, None, None).next_entries(), 50);
    assert_eq!(at(None, None, None, None).next_shown(), 15);
    assert_eq!(at(None, Some(30), None, None).next_shown(), 10);
    assert_eq!(at(None, None, None, None).next_text_limit_kib(), 4096);
    assert_eq!(at(None, None, Some(4096), None).next_text_limit_kib(), 64);
    assert_eq!(at(None, None, None, None).next_image_limit_mib(), 32);
    assert_eq!(at(None, None, None, Some(64)).next_image_limit_mib(), 4);
}

#[test]
fn the_choices_survive_a_round_trip_and_the_keys_are_the_documented_ones() {
    let chosen = ClipboardSettings {
        enabled: Some(false),
        entries: Some(100),
        shown: Some(15),
        images: Some(false),
        pause: Some(true),
        text_limit_kib: Some(256),
        image_limit_mib: Some(4),
    };
    let text = toml::to_string(&chosen).unwrap();
    for key in [
        "enabled",
        "entries",
        "shown",
        "images",
        "pause",
        "text_limit_kib",
        "image_limit_mib",
    ] {
        assert!(text.contains(key), "{key} is not in {text}");
    }
    assert_eq!(toml::from_str::<ClipboardSettings>(&text).unwrap(), chosen);
    assert!(
        toml::to_string(&ClipboardSettings::default())
            .unwrap()
            .is_empty()
    );
}

#[test]
fn a_value_of_the_wrong_kind_is_refused() {
    assert!(toml::from_str::<ClipboardSettings>("enabled = \"yes\"").is_err());
    assert!(toml::from_str::<ClipboardSettings>("entries = -1").is_err());
}

#[test]
fn the_flags_say_what_was_chosen() {
    let chosen = ClipboardSettings {
        enabled: Some(false),
        images: Some(false),
        pause: Some(true),
        ..ClipboardSettings::default()
    };
    assert!(!chosen.enabled() && !chosen.images() && chosen.paused());
    let on = ClipboardSettings {
        enabled: Some(true),
        images: Some(true),
        pause: Some(false),
        ..ClipboardSettings::default()
    };
    assert!(on.enabled() && on.images() && !on.paused());
}
