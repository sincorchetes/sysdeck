use super::*;

fn card() -> Card {
    Card {
        id: "0000:03:00.0".into(),
        hwmon: "hwmon7".into(),
        current: Some(200),
        min: 100,
        max: 250,
        default: Some(220),
    }
}

#[test]
fn a_card_is_named_by_its_place_on_the_pci_bus() {
    assert!(is_card_id("0000:03:00.0"));
    for bad in [
        "",
        "03:00.0",
        "0000:03:00:0",
        "0000:0g:00.0",
        "0000:03:00.0\n",
        "../../x",
        "hwmon7",
    ] {
        assert!(!is_card_id(bad), "{bad:?}");
    }
}

#[test]
fn a_limit_is_inside_what_the_chip_supports_ends_included() {
    assert_eq!(check(&card(), 100), Ok(100));
    assert_eq!(check(&card(), 250), Ok(250));
    for bad in [0, 99, 251, u32::MAX] {
        assert_eq!(
            check(&card(), bad),
            Err(Refusal::OutOfRange { min: 100, max: 250 }),
            "{bad}"
        );
    }
    assert!(
        Refusal::OutOfRange { min: 100, max: 250 }
            .to_string()
            .contains("100 to 250")
    );
}

#[test]
fn watts_become_the_microwatts_of_the_files_without_overflowing() {
    assert_eq!(microwatts(200), 200_000_000);
    assert_eq!(microwatts(u32::MAX), 4_294_967_295_000_000);
}
