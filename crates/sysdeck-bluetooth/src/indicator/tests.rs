use super::*;
use crate::model::Adapter;

fn adapter(powered: bool, discovering: bool, discoverable: bool) -> Adapter {
    Adapter {
        path: "/org/bluez/hci0".into(),
        alias: "laptop".into(),
        address: "00:11:22:33:44:55".into(),
        powered,
        discovering,
        sharing: false,
        discoverable,
    }
}

fn device(address: &str, paired: bool, connected: bool, rssi: Option<i16>) -> Device {
    Device {
        path: format!("/org/bluez/hci0/dev_{address}"),
        address: address.into(),
        alias: format!("dev {address}"),
        paired,
        connected,
        trusted: false,
        rssi,
        battery: None,
        network: None,
    }
}

fn snapshot(devices: Vec<Device>) -> Snapshot {
    Snapshot {
        adapter: Some(adapter(true, false, false)),
        devices,
    }
}

fn pin_of(snapshot: &Snapshot, address: &str) -> Pin {
    dev_of(
        snapshot
            .devices
            .iter()
            .find(|d| d.address == address)
            .unwrap(),
    )
    .pin
}

#[test]
fn a_machine_with_no_adapter_has_no_view() {
    assert_eq!(view_of(&Snapshot::default()), None);
}

#[test]
fn the_view_says_whether_it_is_on_searching_and_findable() {
    let mut now = snapshot(vec![]);
    let view = view_of(&now).unwrap();
    assert_eq!(
        (view.powered, view.searching, view.discoverable),
        (true, false, false)
    );
    now.adapter = Some(adapter(false, true, true));
    let view = view_of(&now).unwrap();
    assert_eq!(
        (view.powered, view.searching, view.discoverable),
        (false, true, true)
    );
}

#[test]
fn the_devices_listed_are_the_paired_and_the_ones_in_range_and_not_what_was_seen_long_ago() {
    let now = snapshot(vec![
        device("01", true, true, None),
        device("02", false, false, Some(-60)),
        device("03", false, false, None),
        device("04", true, false, None),
    ]);
    let names: Vec<_> = view_of(&now)
        .unwrap()
        .devices
        .into_iter()
        .map(|d| d.name)
        .collect();
    assert_eq!(names, ["dev 01", "dev 02", "dev 04"]);
}

#[test]
fn at_most_a_dozen_devices_are_listed() {
    let many = (0..40)
        .map(|n| device(&format!("{n:02}"), true, false, None))
        .collect();
    assert_eq!(
        view_of(&snapshot(many)).unwrap().devices.len(),
        MOST_DEVICES
    );
}

#[test]
fn a_paired_device_is_connected_and_a_connected_one_is_disconnected() {
    let now = snapshot(vec![
        device("01", true, false, None),
        device("02", true, true, None),
    ]);
    assert!(matches!(
        plan(&now, &pin_of(&now, "01")),
        Ok(Command::Connect { device }) if device.ends_with("dev_01")
    ));
    assert!(matches!(
        plan(&now, &pin_of(&now, "02")),
        Ok(Command::Disconnect { device }) if device.ends_with("dev_02")
    ));
}

#[test]
fn a_device_that_is_not_paired_is_left_to_the_window() {
    let now = snapshot(vec![device("03", false, false, Some(-50))]);
    assert!(matches!(
        plan(&now, &pin_of(&now, "03")),
        Err(Chosen::NeedsPairing)
    ));
}

#[test]
fn a_device_that_changed_since_it_was_shown_is_left_alone() {
    let before = snapshot(vec![device("01", true, false, None)]);
    let pin = pin_of(&before, "01");
    // It connected by itself: connecting again would be taking it down.
    let up = snapshot(vec![device("01", true, true, None)]);
    assert!(matches!(plan(&up, &pin), Err(Chosen::Changed)));
    // Gone, or another device under the same place.
    assert!(matches!(
        plan(&snapshot(vec![]), &pin),
        Err(Chosen::Changed)
    ));
    let mut other = device("01", true, false, None);
    other.address = "99".into();
    assert!(matches!(
        plan(&snapshot(vec![other]), &pin),
        Err(Chosen::Changed)
    ));
    // It was paired when it was shown and is not any more (forgotten meanwhile).
    let forgotten = snapshot(vec![device("01", false, false, Some(-70))]);
    assert!(matches!(plan(&forgotten, &pin), Err(Chosen::Changed)));
}
