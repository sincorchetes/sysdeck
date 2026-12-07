use super::*;
use crate::model::rule::parse_guard_entry;

fn sample_usb(port: &str, classes: Vec<UsbClass>, guard_id: Option<u32>) -> UsbDevice {
    UsbDevice {
        port: port.into(),
        vendor_id: "046d".into(),
        product_id: "c52b".into(),
        vendor: "Logitech".into(),
        product: "Receiver".into(),
        serial: String::new(),
        speed_mbps: "12".into(),
        authorized: true,
        is_root_hub: port.starts_with("usb"),
        classes,
        guard_id,
        guard_target: guard_id.map(|_| GuardTarget::Allow),
        guard_hash: "h1".into(),
        guard_rule: None,
    }
}

fn sample_bolt(is_host: bool, status: BoltStatus, stored: bool) -> BoltDevice {
    BoltDevice {
        object_path: "/org/freedesktop/bolt/devices/00112233-4455".into(),
        uid: "00112233-4455".into(),
        name: "Dock".into(),
        vendor: "CalDigit".into(),
        is_host,
        status,
        stored,
        policy: "default".into(),
        generation: 4,
    }
}

#[test]
fn root_hubs_cannot_be_blocked_and_hid_or_reject_requires_typed_id() {
    let root = sample_usb("usb1", vec![UsbClass::Hub], Some(1));
    assert_eq!(
        check_usb_policy(&root, GuardTarget::Block),
        Err(Denial::RootHub)
    );
    assert_eq!(
        check_usb_policy(&root, GuardTarget::Reject),
        Err(Denial::RootHub)
    );
    assert_eq!(
        check_usb_policy(&root, GuardTarget::Allow),
        Ok(ConfirmKind::YesNo)
    );

    let kbd = sample_usb("1-2", vec![UsbClass::Hid], Some(2));
    assert_eq!(
        check_usb_policy(&kbd, GuardTarget::Block),
        Ok(ConfirmKind::TypeId)
    );
    assert_eq!(confirm_token(&kbd), "046d:c52b");

    let cam = sample_usb("1-3", vec![UsbClass::Camera], Some(3));
    assert_eq!(
        check_usb_policy(&cam, GuardTarget::Block),
        Ok(ConfirmKind::YesNo)
    );
    assert_eq!(
        check_usb_policy(&cam, GuardTarget::Reject),
        Ok(ConfirmKind::TypeId)
    );

    let unmanaged = sample_usb("1-4", vec![UsbClass::Camera], None);
    assert_eq!(
        check_usb_policy(&unmanaged, GuardTarget::Block),
        Err(Denial::NoUsbGuard)
    );
}

#[test]
fn usbguard_pin_detects_id_or_hash_shifts() {
    let kbd = sample_usb("1-2", vec![UsbClass::Hid], Some(5));
    let pin = UsbGuardPin::of(&kbd).unwrap();
    let same = parse_guard_entry(5, r#"allow id 046d:c52b hash "h1""#).unwrap();
    let shifted = parse_guard_entry(5, r#"allow id 1050:0407 hash "h2""#).unwrap();
    assert!(pin.matches_entry(&same));
    assert!(!pin.matches_entry(&shifted));
}

#[test]
fn bolt_host_and_malformed_paths_or_uids_are_refused() {
    let host = sample_bolt(true, BoltStatus::Authorized, true);
    assert_eq!(check_bolt_forget(&host), Err(Denial::BoltHost));

    let mut dock = sample_bolt(false, BoltStatus::Connected, false);
    assert!(check_bolt_authorize(&dock).is_ok());
    assert!(check_bolt_enroll(&dock).is_ok());
    assert_eq!(check_bolt_forget(&dock), Err(Denial::NotStored));

    dock.uid = "evil/../uid".into();
    assert_eq!(check_bolt_authorize(&dock), Err(Denial::InvalidBoltId));
}
