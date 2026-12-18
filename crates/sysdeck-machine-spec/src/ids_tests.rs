use super::*;

#[test]
fn macs_parse_print_and_refuse_bad_forms() {
    let mac = Mac::parse("52:54:00:AB:cd:EF").unwrap();
    assert_eq!(mac.to_string(), "52:54:00:ab:cd:ef");
    for bad in [
        "",
        "52:54:00:ab:cd",
        "52:54:00:ab:cd:ef:01",
        "52-54-00-ab-cd-ef",
        "5:54:00:ab:cd:ef",
        "52:54:00:ab:cd:eg",
        "01:54:00:ab:cd:ef",
        "ff:ff:ff:ff:ff:ff",
        "00:00:00:00:00:00",
        "52:54:00:ab:cd:+f",
        "52:54:00:ab:cd:ef ",
    ] {
        assert!(Mac::parse(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn a_mac_setting_is_auto_or_fixed() {
    assert_eq!(
        MacSetting::try_from("auto".to_owned()).unwrap(),
        MacSetting::Auto
    );
    assert!(matches!(
        MacSetting::try_from("52:54:00:00:00:01".to_owned()),
        Ok(MacSetting::Fixed(_))
    ));
    assert!(MacSetting::try_from("AUTO".to_owned()).is_err());
    assert_eq!(MacSetting::default(), MacSetting::Auto);
}

#[test]
fn uuids_round_trip_and_refuse_bad_forms() {
    let text = "5d1c3a6e-0b0a-4e5b-9b61-7a2f3c0e8d11";
    assert_eq!(MachineUuid::parse(text).unwrap().to_string(), text);
    assert_eq!(
        MachineUuid::parse(&text.to_uppercase())
            .unwrap()
            .to_string(),
        text
    );
    for bad in [
        "",
        "5d1c3a6e0b0a4e5b9b617a2f3c0e8d11",
        "5d1c3a6e-0b0a-4e5b-9b61-7a2f3c0e8d1",
        "5d1c3a6e-0b0a-4e5b-9b61-7a2f3c0e8d1g",
        "00000000-0000-0000-0000-000000000000",
        "{5d1c3a6e-0b0a-4e5b-9b61-7a2f3c0e8d11}",
        "5d1c3a6e-0b0a-4e5b-9b61-+a2f3c0e8d11",
    ] {
        assert!(MachineUuid::parse(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn pci_addresses_round_trip_and_hold_their_ranges() {
    assert_eq!(
        PciAddress::parse("0000:03:00.0").unwrap().to_string(),
        "0000:03:00.0"
    );
    assert_eq!(
        PciAddress::parse("FFFF:ff:1f.7").unwrap().to_string(),
        "ffff:ff:1f.7"
    );
    for bad in [
        "",
        "0000:03:00.8",
        "0000:03:20.0",
        "0000:03:00",
        "000:03:00.00",
        "0000-03-00.0",
        "0000:03:00.0 ",
        "0000:0g:00.0",
        "0000:03:00:0",
        "\u{e9}000:03:00.0",
        "0000:+3:00.0",
    ] {
        assert!(PciAddress::parse(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn usb_ids_round_trip_and_refuse_bad_forms() {
    assert_eq!(UsbId::parse("046D:c52b").unwrap().to_string(), "046d:c52b");
    for bad in [
        "",
        "046d",
        "046d:c52",
        "46d:c52b",
        "046d:c52b:00",
        "046g:c52b",
        "046d c52b",
        "+46d:c52b",
    ] {
        assert!(UsbId::parse(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn sha256_is_sixty_four_hex_digits_kept_lowercase() {
    let upper = "A".repeat(64);
    assert_eq!(Sha256Hex::parse(&upper).unwrap().as_str(), "a".repeat(64));
    assert!(Sha256Hex::parse(&"a".repeat(63)).is_err());
    assert!(Sha256Hex::parse(&"a".repeat(65)).is_err());
    assert!(Sha256Hex::parse(&format!("{}g", "a".repeat(63))).is_err());
    assert!(Sha256Hex::try_from("<hash the user got from the vendor>".to_owned()).is_err());
}
