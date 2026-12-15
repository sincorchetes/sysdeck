use super::*;
use crate::model::{Adapter, Device};

fn snapshot(powered: bool, paired: bool) -> Snapshot {
    Snapshot {
        adapter: Some(Adapter {
            path: "/org/bluez/hci0".into(),
            alias: "box".into(),
            address: "AA:BB:CC:DD:EE:FF".into(),
            powered,
            discovering: false,
            sharing: false,
            discoverable: false,
        }),
        devices: vec![Device {
            path: "/org/bluez/hci0/dev_1".into(),
            address: "11:22:33:44:55:66".into(),
            alias: "Phone".into(),
            paired,
            connected: false,
            trusted: false,
            rssi: None,
            battery: None,
            network: None,
        }],
    }
}

#[test]
fn bluez_is_enabled_and_powered_on_boot_as_the_adapter_is_now() {
    let on = config(&snapshot(true, false), true).unwrap();
    assert!(on.contains("hardware.bluetooth.enable = true;"));
    assert!(on.contains("hardware.bluetooth.powerOnBoot = true;"));
    let off = config(&snapshot(false, false), true).unwrap();
    assert!(off.contains("hardware.bluetooth.powerOnBoot = false;"));
}

#[test]
fn paired_devices_are_said_not_to_be_written() {
    let text = config(&snapshot(true, true), true).unwrap();
    assert!(text.contains("# Paired devices are kept by BlueZ"));
    assert!(!text.contains("Phone") && !text.contains("11:22:33"));
    assert!(
        !config(&snapshot(true, false), true)
            .unwrap()
            .contains("Paired")
    );
}

#[test]
fn no_adapter_or_a_machine_that_is_not_declarative_has_nothing_to_show() {
    assert_eq!(config(&Snapshot::default(), true), None);
    assert_eq!(config(&snapshot(true, false), false), None);
}
