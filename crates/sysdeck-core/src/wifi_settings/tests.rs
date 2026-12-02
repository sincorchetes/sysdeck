use super::*;
use crate::netconf::ClientError;

fn settings() -> WifiSettings {
    WifiSettings {
        autoconnect: true,
        priority: 0,
        metered: Metered::Unknown,
        mac: MacMode::Default,
        bssid: String::new(),
        band: Band::Any,
        power_save: PowerSave::Default,
    }
}

#[test]
fn a_hardware_address_is_six_pairs_of_hex_digits() {
    assert!(is_mac("aa:BB:00:11:22:33"));
    for bad in [
        "",
        "aa:bb:cc:dd:ee",
        "aa:bb:cc:dd:ee:ff:00",
        "aa-bb-cc-dd-ee-ff",
        "gg:bb:cc:dd:ee:ff",
        "a:b:c:d:e:f",
    ] {
        assert!(!is_mac(bad), "{bad}");
    }
}

#[test]
fn good_settings_pass_and_each_fault_is_told_apart() {
    assert_eq!(validate(&settings()), Ok(()));
    let with = |change: fn(&mut WifiSettings)| {
        let mut s = settings();
        change(&mut s);
        validate(&s)
    };
    assert_eq!(with(|s| s.priority = 999), Ok(()));
    assert_eq!(with(|s| s.priority = -999), Ok(()));
    assert_eq!(with(|s| s.priority = 1000), Err(Invalid::Priority));
    assert_eq!(with(|s| s.priority = -1000), Err(Invalid::Priority));
    assert_eq!(with(|s| s.bssid = "aa:bb:cc:dd:ee:ff".into()), Ok(()));
    assert_eq!(with(|s| s.bssid = "nope".into()), Err(Invalid::Bssid));
    assert_eq!(
        with(|s| s.mac = MacMode::Fixed("nope".into())),
        Err(Invalid::Mac)
    );
    assert_eq!(
        with(|s| s.mac = MacMode::Fixed("00:11:22:33:44:55".into())),
        Ok(())
    );
}

#[test]
fn a_refused_edit_of_the_client_is_not_wifi_and_a_bus_reason_is_kept() {
    let edit = ClientError::Edit(crate::netconf::EditError::Invalid(
        crate::netconf::ConfigError::NoAddress,
    ));
    assert_eq!(SettingsError::from(edit), SettingsError::WrongKind);
    let bus = ClientError::Bus("denied".into());
    assert_eq!(
        SettingsError::from(bus),
        SettingsError::Bus("denied".into())
    );
}
