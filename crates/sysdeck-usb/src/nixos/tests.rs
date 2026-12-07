use super::*;
use crate::model::UsbGuardState;

fn dev(vid: &str, pid: &str, product: &str, authorized: bool) -> UsbDevice {
    UsbDevice {
        port: "1-1".into(),
        vendor_id: vid.into(),
        product_id: pid.into(),
        vendor: "Vendor".into(),
        product: product.into(),
        serial: String::new(),
        speed_mbps: "480".into(),
        authorized,
        is_root_hub: false,
        classes: Vec::new(),
        guard_id: None,
        guard_target: None,
        guard_hash: String::new(),
        guard_rule: None,
    }
}

#[test]
fn generates_usbguard_and_bolt_options_and_escapes_nix_interpolation() {
    let snap = Snapshot {
        usb: vec![
            dev("046d", "c52b", "Receiver ${evil} \"q\"", true),
            dev("1050", "0407", "BlockedKey", false),
        ],
        usbguard: UsbGuardState::Absent,
        bolt: BoltState::Active {
            security_level: "user".into(),
            auth_mode: "enabled".into(),
            iommu: Some(true),
            devices: Vec::new(),
        },
    };
    assert_eq!(config(&snap, false), None);
    let nix = config(&snap, true).unwrap();
    assert!(nix.contains("services.usbguard.enable = true;"), "{nix}");
    assert!(nix.contains("services.usbguard.dbus.enable = true;"));
    assert!(nix.contains("allow id 046d:c52b"));
    assert!(!nix.contains("1050:0407"), "unauthorized devices excluded");
    assert!(
        nix.contains("\\${evil}"),
        "Nix interpolation escaped: {nix}"
    );
    assert!(nix.contains("services.hardware.bolt.enable = true;"));
}
