#![allow(clippy::unwrap_used)]

use zbus::{OwnedVariant, Variant};

use super::*;

fn properties() -> Properties {
    let mut properties = Properties::new();
    let mut put = |name: &str, value: Variant<'_>| {
        properties.insert(name.to_owned(), OwnedVariant::try_from(value).unwrap());
    };
    put("User", Variant::from(""));
    put("RemoveIPC", Variant::from(false));
    put("CapabilityBoundingSet", Variant::from(u64::MAX));
    put("NoNewPrivileges", Variant::from(true));
    put("ProtectSystem", Variant::from("strict"));
    put("UMask", Variant::from(0o077_u32));
    properties
}

#[test]
fn a_system_manager_is_asked_about_everything() {
    let settings = settings(&properties(), false);
    assert_eq!(settings.texts.get("User").map(String::as_str), Some(""));
    assert_eq!(settings.flags.get("RemoveIPC"), Some(&false));
    assert_eq!(settings.capabilities, Some(u64::MAX));
    assert_eq!(settings.flags.get("NoNewPrivileges"), Some(&true));
    assert_eq!(
        settings.texts.get("ProtectSystem").map(String::as_str),
        Some("strict")
    );
    assert_eq!(settings.umask, Some(0o077));
}

#[test]
fn a_user_manager_is_not_asked_what_it_cannot_do_for_a_service() {
    let settings = settings(&properties(), true);
    assert!(!settings.texts.contains_key("User"));
    assert!(!settings.flags.contains_key("RemoveIPC"));
    assert_eq!(settings.capabilities, None);
    // What it can do is read as before.
    assert_eq!(settings.flags.get("NoNewPrivileges"), Some(&true));
    assert_eq!(
        settings.texts.get("ProtectSystem").map(String::as_str),
        Some("strict")
    );
    assert_eq!(settings.umask, Some(0o077));
}

#[test]
fn only_those_three_settings_are_left_out_and_only_for_a_user_manager() {
    for name in ["User", "RemoveIPC", "CapabilityBoundingSet"] {
        assert!(applies(name, false), "{name}");
        assert!(!applies(name, true), "{name}");
    }
    for name in ["NoNewPrivileges", "ProtectHome", "UMask", "DynamicUser"] {
        assert!(applies(name, false), "{name}");
        assert!(applies(name, true), "{name}");
    }
}

#[test]
fn what_a_user_manager_leaves_out_counts_neither_for_nor_against() {
    let mut open = settings(&properties(), false);
    open.capabilities = Some(u64::MAX);
    let with = audit("a.service", &open);
    let without = audit("a.service", &settings(&properties(), true));
    assert!(with.open.iter().any(|f| f.name == "CapabilityBoundingSet"));
    assert!(
        !without
            .open
            .iter()
            .any(|f| f.name == "CapabilityBoundingSet")
    );
    assert!(!without.open.iter().any(|f| f.name == "User"));
    assert_eq!(with.known - without.known, 3);
}
