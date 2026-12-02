use std::collections::HashMap;

use super::*;
use crate::behavior::{MacMode, Metered};

fn owned<'a, T>(value: T) -> zbus::OwnedVariant
where
    Variant<'a>: From<T>,
{
    Variant::from(value).try_to_owned().unwrap()
}

fn section(pairs: Vec<(&str, zbus::OwnedVariant)>) -> HashMap<String, zbus::OwnedVariant> {
    pairs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect()
}

fn profile(kind: &str) -> Settings {
    Settings::from([
        (
            "connection".to_owned(),
            section(vec![
                ("type", owned(kind.to_owned())),
                ("id", owned("lan".to_owned())),
            ]),
        ),
        (
            "802-3-ethernet".to_owned(),
            section(vec![("port", owned("tp".to_owned()))]),
        ),
    ])
}

fn some() -> WiredSettings {
    WiredSettings {
        autoconnect: false,
        priority: 5,
        metered: Metered::No,
        mac: MacMode::Stable,
        mtu: 9000,
        negotiation: Negotiation::Fixed {
            speed: 1000,
            full_duplex: true,
        },
        wake_on_lan: WakeOnLan::Magic,
    }
}

fn base() -> WiredSettings {
    WiredSettings {
        autoconnect: true,
        priority: 0,
        metered: Metered::Unknown,
        mac: MacMode::Default,
        mtu: 0,
        negotiation: Negotiation::Default,
        wake_on_lan: WakeOnLan::Default,
    }
}

#[test]
fn a_profile_with_nothing_set_reads_as_the_defaults() {
    assert_eq!(read_settings(&profile("802-3-ethernet")), Some(base()));
}

#[test]
fn what_is_written_is_read_back() {
    let written = write_settings(profile("802-3-ethernet"), &some()).unwrap();
    assert_eq!(read_settings(&written), Some(some()));
    assert!(
        written["802-3-ethernet"].contains_key("port"),
        "the rest stays"
    );
}

#[test]
fn each_way_of_settling_the_link_is_written_and_read_back() {
    for negotiation in [
        Negotiation::Default,
        Negotiation::Auto,
        Negotiation::Fixed {
            speed: 100,
            full_duplex: false,
        },
    ] {
        let wanted = WiredSettings {
            negotiation,
            ..base()
        };
        let written = write_settings(profile("802-3-ethernet"), &wanted).unwrap();
        assert_eq!(read_settings(&written).unwrap().negotiation, negotiation);
    }
}

#[test]
fn each_wake_on_lan_setting_is_written_and_read_back_and_a_custom_one_is_kept() {
    for wake_on_lan in [
        WakeOnLan::Default,
        WakeOnLan::Ignore,
        WakeOnLan::Off,
        WakeOnLan::Magic,
        WakeOnLan::Any,
        WakeOnLan::Custom(0x44),
    ] {
        let wanted = WiredSettings {
            wake_on_lan,
            ..base()
        };
        let written = write_settings(profile("802-3-ethernet"), &wanted).unwrap();
        assert_eq!(read_settings(&written).unwrap().wake_on_lan, wake_on_lan);
    }
}

#[test]
fn what_is_left_at_its_default_is_taken_out_of_the_profile() {
    let written = write_settings(profile("802-3-ethernet"), &some()).unwrap();
    let cleared = write_settings(written, &base()).unwrap();
    let wired = &cleared["802-3-ethernet"];
    for key in [
        "mtu",
        "cloned-mac-address",
        "auto-negotiate",
        "speed",
        "duplex",
        "wake-on-lan",
    ] {
        assert!(!wired.contains_key(key), "{key}");
    }
}

#[test]
fn values_out_of_range_read_as_the_default() {
    let mut odd = profile("802-3-ethernet");
    let wired = odd.get_mut("802-3-ethernet").unwrap();
    wired.insert("mtu".into(), owned(5_u32));
    wired.insert("speed".into(), owned(777_u32));
    wired.insert("duplex".into(), owned("full".to_owned()));
    let found = read_settings(&odd).unwrap();
    assert_eq!((found.mtu, found.negotiation), (0, Negotiation::Default));
}

#[test]
fn a_profile_that_is_not_wired_is_refused_both_ways() {
    assert_eq!(read_settings(&profile("802-11-wireless")), None);
    assert_eq!(write_settings(profile("vpn"), &some()), None);
}
