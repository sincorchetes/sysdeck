use super::*;

fn value<'a, T>(v: T) -> OwnedVariant
where
    Variant<'a>: From<T>,
{
    Variant::from(v).try_to_owned().unwrap()
}

fn props(list: Vec<(&str, OwnedVariant)>) -> Properties {
    list.into_iter().map(|(k, v)| (k.to_owned(), v)).collect()
}

#[test]
fn only_a_modem_device_is_read_with_its_name_state_and_where_modemmanager_has_it() {
    let modem = props(vec![
        ("DeviceType", value(8_u32)),
        ("Interface", value("cdc-wdm0")),
        ("Udi", value("/org/freedesktop/ModemManager1/Modem/0")),
        ("State", value(100_u32)),
    ]);
    let found = device(&modem).unwrap();
    assert_eq!(found.interface, "cdc-wdm0");
    assert_eq!(found.udi, "/org/freedesktop/ModemManager1/Modem/0");
    assert_eq!(found.state, LinkState::Connected);
    for other in [1_u32, 2, 10] {
        assert!(
            device(&props(vec![("DeviceType", value(other))])).is_none(),
            "{other}"
        );
    }
}

#[test]
fn the_state_follows_the_codes_of_networkmanager() {
    for (code, expected) in [
        (30, LinkState::Disconnected),
        (60, LinkState::Connecting),
        (100, LinkState::Connected),
        (120, LinkState::Disconnected),
        (10, LinkState::Unavailable),
    ] {
        assert_eq!(link_state(code), expected, "{code}");
    }
}

#[test]
fn the_technology_is_the_best_generation_the_modem_reports() {
    assert_eq!(technology(0), Technology::Unknown);
    assert_eq!(technology(1 << 4), Technology::Gsm, "edge");
    assert_eq!(technology(1 << 9), Technology::Umts, "hspa+");
    assert_eq!(technology((1 << 9) | (1 << 14)), Technology::Lte);
    assert_eq!(technology((1 << 14) | (1 << 15)), Technology::Nr);
    assert_eq!(technology(1 << 17), Technology::Lte, "nb-iot");
}

#[test]
fn the_lock_follows_the_codes_of_modemmanager() {
    assert_eq!(lock(0), Lock::Unknown);
    assert_eq!(lock(1), Lock::None);
    assert_eq!(lock(2), Lock::Pin);
    assert_eq!(lock(3), Lock::Puk);
    assert_eq!(lock(7), Lock::Other);
}

#[test]
fn what_modemmanager_says_is_read_and_the_signal_is_a_percentage() {
    let modem = props(vec![
        ("Manufacturer", value("Quectel")),
        ("Model", value("EC25")),
        ("SignalQuality", value((77_u32, true))),
        ("AccessTechnologies", value(1_u32 << 14)),
        ("UnlockRequired", value(2_u32)),
        (
            "Sim",
            value(ObjectPath::try_from("/org/freedesktop/ModemManager1/SIM/0").unwrap()),
        ),
    ]);
    let threegpp = props(vec![("OperatorName", value("Orange"))]);
    let found = info(&modem, &threegpp);
    assert_eq!(found.name, "Quectel EC25");
    assert_eq!(
        (found.signal, found.technology, found.lock),
        (Some(77), Some(Technology::Lte), Some(Lock::Pin))
    );
    assert_eq!(
        found.sim.as_deref(),
        Some("/org/freedesktop/ModemManager1/SIM/0")
    );
    assert_eq!(found.operator.as_deref(), Some("Orange"));
}

#[test]
fn a_signal_over_a_hundred_is_cut_and_what_is_missing_is_nothing() {
    let modem = props(vec![("SignalQuality", value((250_u32, true)))]);
    assert_eq!(info(&modem, &Properties::new()).signal, Some(100));
    assert_eq!(
        info(&Properties::new(), &Properties::new()),
        Info::default()
    );
}

#[test]
fn text_from_the_modem_is_cleaned_and_a_sim_outside_the_tree_is_not_taken() {
    let modem = props(vec![
        ("Manufacturer", value("A\u{1b}[31m")),
        (
            "Sim",
            value(ObjectPath::try_from("/org/bluez/hci0").unwrap()),
        ),
    ]);
    let found = info(&modem, &props(vec![("OperatorName", value("Op\u{7}"))]));
    assert_eq!(found.name, "A?[31m");
    assert_eq!(found.sim, None);
    assert_eq!(found.operator.as_deref(), Some("Op?"));
}

#[test]
fn the_ip_configuration_is_where_the_device_points_or_nowhere() {
    let with = props(vec![(
        "Ip4Config",
        value(ObjectPath::try_from("/ip/1").unwrap()),
    )]);
    assert_eq!(ip_config_path(&with, "Ip4Config"), "/ip/1");
    let none = props(vec![(
        "Ip4Config",
        value(ObjectPath::try_from("/").unwrap()),
    )]);
    assert_eq!(ip_config_path(&none, "Ip4Config"), "");
    assert_eq!(ip_config_path(&Properties::new(), "Ip4Config"), "");
}
