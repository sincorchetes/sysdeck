use zbus::Variant;

use super::*;

pub(super) fn value<'a, T>(v: T) -> OwnedVariant
where
    Variant<'a>: From<T>,
{
    Variant::from(v).try_to_owned().unwrap()
}

pub(super) fn props(list: Vec<(&str, OwnedVariant)>) -> Properties {
    list.into_iter().map(|(k, v)| (k.to_owned(), v)).collect()
}

pub(super) fn add(objects: &mut Objects, path: &str, interfaces: Vec<(&str, Properties)>) {
    let interfaces = interfaces
        .into_iter()
        .map(|(name, p)| (name.to_owned(), p))
        .collect();
    objects.insert(OwnedObjectPath::try_from(path).unwrap(), interfaces);
}

fn adapter_props(alias: &str, powered: bool, discovering: bool) -> Properties {
    props(vec![
        ("Alias", value(alias)),
        ("Address", value("00:11:22:33:44:55")),
        ("Powered", value(powered)),
        ("Discovering", value(discovering)),
    ])
}

pub(super) fn device_props(alias: &str, paired: bool, connected: bool) -> Properties {
    props(vec![
        ("Alias", value(alias)),
        ("Address", value("AA:BB:CC:DD:EE:FF")),
        ("Paired", value(paired)),
        ("Connected", value(connected)),
        ("Trusted", value(true)),
    ])
}

pub(super) fn one_adapter() -> Objects {
    let mut objects = Objects::new();
    add(
        &mut objects,
        "/org/bluez/hci0",
        vec![(ADAPTER, adapter_props("laptop", true, false))],
    );
    objects
}

#[test]
fn without_an_adapter_there_is_nothing() {
    assert_eq!(snapshot(&Objects::new()), Snapshot::default());
    let mut objects = Objects::new();
    add(
        &mut objects,
        "/org/bluez/hci0/dev_AA",
        vec![(DEVICE, device_props("lonely", true, false))],
    );
    assert_eq!(
        snapshot(&objects).adapter,
        None,
        "a device alone is not shown"
    );
}

#[test]
fn the_adapter_is_read_with_its_state() {
    let objects = one_adapter();
    let adapter = snapshot(&objects).adapter.unwrap();
    assert_eq!(adapter.path, "/org/bluez/hci0");
    assert_eq!(adapter.alias, "laptop");
    assert_eq!(adapter.address, "00:11:22:33:44:55");
    assert!(adapter.powered && !adapter.discovering);

    let mut objects = Objects::new();
    add(
        &mut objects,
        "/org/bluez/hci0",
        vec![(ADAPTER, adapter_props("x", false, true))],
    );
    let adapter = snapshot(&objects).adapter.unwrap();
    assert!(!adapter.powered && adapter.discovering);
}

#[test]
fn the_adapter_name_falls_back_to_its_name_and_then_to_bluetooth() {
    let mut objects = Objects::new();
    add(
        &mut objects,
        "/org/bluez/hci0",
        vec![(ADAPTER, props(vec![("Name", value("hostname"))]))],
    );
    assert_eq!(snapshot(&objects).adapter.unwrap().alias, "hostname");
    add(
        &mut objects,
        "/org/bluez/hci0",
        vec![(ADAPTER, Properties::new())],
    );
    assert_eq!(snapshot(&objects).adapter.unwrap().alias, "Bluetooth");
}

#[test]
fn the_first_adapter_by_path_is_the_one_shown_and_only_its_devices() {
    let mut objects = Objects::new();
    for (path, alias) in [("/org/bluez/hci1", "second"), ("/org/bluez/hci0", "first")] {
        add(
            &mut objects,
            path,
            vec![(ADAPTER, adapter_props(alias, true, false))],
        );
    }
    add(
        &mut objects,
        "/org/bluez/hci0/dev_A",
        vec![(DEVICE, device_props("mine", true, false))],
    );
    add(
        &mut objects,
        "/org/bluez/hci1/dev_B",
        vec![(DEVICE, device_props("not mine", true, false))],
    );
    let snap = snapshot(&objects);
    assert_eq!(snap.adapter.unwrap().alias, "first");
    assert_eq!(snap.devices.len(), 1);
    assert_eq!(snap.devices[0].alias, "mine");
}

#[test]
fn a_path_that_only_starts_like_the_adapter_is_not_its_device() {
    let mut objects = one_adapter();
    add(
        &mut objects,
        "/org/bluez/hci01/dev_A",
        vec![(DEVICE, device_props("other adapter", true, false))],
    );
    assert!(snapshot(&objects).devices.is_empty());
}

#[test]
fn a_device_is_read_with_its_state_signal_and_battery() {
    let mut objects = one_adapter();
    let mut properties = device_props("Headset", true, true);
    properties.insert("RSSI".into(), value(-52_i16));
    add(
        &mut objects,
        "/org/bluez/hci0/dev_A",
        vec![
            (DEVICE, properties),
            (BATTERY, props(vec![("Percentage", value(80_u8))])),
        ],
    );
    let device = snapshot(&objects).devices.remove(0);
    assert_eq!(device.path, "/org/bluez/hci0/dev_A");
    assert_eq!(device.alias, "Headset");
    assert_eq!(device.address, "AA:BB:CC:DD:EE:FF");
    assert!(device.paired && device.connected && device.trusted);
    assert_eq!((device.rssi, device.battery), (Some(-52), Some(80)));
}

#[test]
fn a_device_without_signal_or_battery_has_neither() {
    let mut objects = one_adapter();
    add(
        &mut objects,
        "/org/bluez/hci0/dev_A",
        vec![(DEVICE, device_props("Plain", false, false))],
    );
    let device = snapshot(&objects).devices.remove(0);
    assert_eq!((device.rssi, device.battery), (None, None));
    assert!(!device.paired && !device.connected);
}

#[test]
fn a_device_without_an_alias_is_named_by_its_name_and_then_its_address() {
    let mut objects = one_adapter();
    add(
        &mut objects,
        "/org/bluez/hci0/dev_A",
        vec![(
            DEVICE,
            props(vec![("Name", value("by name")), ("Address", value("AA"))]),
        )],
    );
    add(
        &mut objects,
        "/org/bluez/hci0/dev_B",
        vec![(DEVICE, props(vec![("Address", value("BB"))]))],
    );
    let mut names: Vec<_> = snapshot(&objects)
        .devices
        .into_iter()
        .map(|d| d.alias)
        .collect();
    names.sort();
    assert_eq!(names, ["BB", "by name"]);
}

#[test]
fn properties_of_the_wrong_type_are_left_out_without_a_panic() {
    let mut objects = one_adapter();
    add(
        &mut objects,
        "/org/bluez/hci0/dev_A",
        vec![(
            DEVICE,
            props(vec![
                ("Alias", value(7_u32)),
                ("Paired", value("yes")),
                ("RSSI", value("loud")),
            ]),
        )],
    );
    let device = snapshot(&objects).devices.remove(0);
    assert!(!device.paired);
    assert_eq!(device.rssi, None);
}

#[test]
fn a_battery_above_a_hundred_percent_is_capped() {
    let mut objects = one_adapter();
    add(
        &mut objects,
        "/org/bluez/hci0/dev_A",
        vec![
            (DEVICE, device_props("Odd", true, true)),
            (BATTERY, props(vec![("Percentage", value(250_u8))])),
        ],
    );
    assert_eq!(snapshot(&objects).devices[0].battery, Some(100));
}

#[test]
fn an_object_that_is_not_a_device_is_ignored() {
    let mut objects = one_adapter();
    add(
        &mut objects,
        "/org/bluez/hci0/dev_A/service0001",
        vec![("org.bluez.GattService1", Properties::new())],
    );
    assert!(snapshot(&objects).devices.is_empty());
}

#[test]
fn names_chosen_by_a_device_cannot_carry_an_escape_sequence() {
    let mut objects = one_adapter();
    add(
        &mut objects,
        "/org/bluez/hci0/dev_A",
        vec![(DEVICE, device_props("evil\x1b]52;c;AAAA\x07", true, false))],
    );
    let alias = snapshot(&objects).devices.remove(0).alias;
    assert!(!alias.contains(['\x1b', '\x07']), "{alias:?}");
}

#[test]
fn devices_come_out_sorted_and_a_flood_keeps_the_ones_that_matter() {
    let mut objects = one_adapter();
    for n in 0..MAX_DEVICES + 50 {
        add(
            &mut objects,
            &format!("/org/bluez/hci0/dev_{n:04}"),
            vec![(DEVICE, device_props(&format!("noise {n:04}"), false, false))],
        );
    }
    add(
        &mut objects,
        "/org/bluez/hci0/dev_ZZZZ",
        vec![(DEVICE, device_props("zzz mine", true, true))],
    );
    let devices = snapshot(&objects).devices;
    assert_eq!(devices.len(), MAX_DEVICES);
    assert_eq!(devices[0].alias, "zzz mine", "connected ones come first");
}
