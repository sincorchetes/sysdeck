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
                ("id", owned("cafe".to_owned())),
            ]),
        ),
        (
            "802-11-wireless".to_owned(),
            section(vec![("ssid", owned(b"cafe".to_vec()))]),
        ),
    ])
}

fn some() -> WifiSettings {
    WifiSettings {
        autoconnect: false,
        priority: 20,
        metered: Metered::Yes,
        mac: MacMode::Random,
        bssid: "AA:BB:CC:DD:EE:FF".into(),
        band: Band::A,
        power_save: PowerSave::Disable,
    }
}

#[test]
fn a_profile_with_nothing_set_reads_as_the_defaults() {
    let found = read_settings(&profile("802-11-wireless")).unwrap();
    assert!(found.autoconnect);
    assert_eq!(
        (
            found.priority,
            found.metered,
            found.mac.clone(),
            found.band,
            found.power_save
        ),
        (
            0,
            Metered::Unknown,
            MacMode::Default,
            Band::Any,
            PowerSave::Default
        )
    );
    assert!(found.bssid.is_empty());
}

#[test]
fn what_is_written_is_read_back() {
    let written = write_settings(profile("802-11-wireless"), &some()).unwrap();
    assert_eq!(read_settings(&written), Some(some()));
}

#[test]
fn what_is_left_at_its_default_is_taken_out_of_the_profile() {
    let written = write_settings(profile("802-11-wireless"), &some()).unwrap();
    let default = WifiSettings {
        mac: MacMode::Default,
        bssid: String::new(),
        band: Band::Any,
        power_save: PowerSave::Default,
        ..some()
    };
    let cleared = write_settings(written, &default).unwrap();
    let wireless = &cleared["802-11-wireless"];
    for key in ["cloned-mac-address", "bssid", "band", "powersave"] {
        assert!(!wireless.contains_key(key), "{key}");
    }
    assert!(
        wireless.contains_key("ssid"),
        "the rest of the profile stays"
    );
}

#[test]
fn the_bssid_travels_as_six_bytes() {
    let written = write_settings(profile("802-11-wireless"), &some()).unwrap();
    let array: zbus::Array = written["802-11-wireless"]["bssid"].downcast_ref().unwrap();
    let bytes: Vec<u8> = array.iter().map(|b| b.downcast_ref().unwrap()).collect();
    assert_eq!(bytes, [0xAA, 0xBB, 0xCC, 0xDD, 0xEE, 0xFF]);
}

#[test]
fn a_hand_set_hardware_address_is_kept_and_a_strange_one_is_not_taken() {
    let fixed = WifiSettings {
        mac: MacMode::Fixed("00:11:22:33:44:55".into()),
        ..some()
    };
    let written = write_settings(profile("802-11-wireless"), &fixed).unwrap();
    assert_eq!(read_settings(&written).unwrap().mac, fixed.mac);
    let mut odd = profile("802-11-wireless");
    odd.get_mut("802-11-wireless")
        .unwrap()
        .insert("cloned-mac-address".into(), owned("\u{1b}[31m".to_owned()));
    assert_eq!(read_settings(&odd).unwrap().mac, MacMode::Default);
}

#[test]
fn values_out_of_range_read_as_the_default() {
    let mut odd = profile("802-11-wireless");
    let connection = odd.get_mut("connection").unwrap();
    connection.insert("autoconnect-priority".into(), owned(100_000_i32));
    connection.insert("metered".into(), owned(77_i32));
    odd.get_mut("802-11-wireless")
        .unwrap()
        .insert("powersave".into(), owned(9_u32));
    let found = read_settings(&odd).unwrap();
    assert_eq!(
        (found.priority, found.metered, found.power_save),
        (0, Metered::Unknown, PowerSave::Default)
    );
}

#[test]
fn a_profile_that_is_not_wifi_is_refused_both_ways() {
    assert_eq!(read_settings(&profile("vpn")), None);
    assert_eq!(write_settings(profile("802-3-ethernet"), &some()), None);
}
