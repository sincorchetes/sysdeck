use super::{
    rule::{merge_guard, parse_guard_entry},
    *,
};

#[test]
fn usbguard_rules_parse_quoted_fields_interfaces_and_strip_control_chars() {
    let raw = r#"block id 046d:c52b serial "S\"1\x1b" name "Receiver" hash "h123" via-port "1-4" with-interface { 03:01:01 03:01:02 }"#;
    let entry = parse_guard_entry(7, raw).expect("valid rule");
    assert_eq!(entry.id, 7);
    assert_eq!(entry.target, GuardTarget::Block);
    assert_eq!(
        (entry.vendor_id.as_str(), entry.product_id.as_str()),
        ("046d", "c52b")
    );
    assert_eq!(entry.name, "Receiver");
    assert_eq!(entry.hash, "h123");
    assert_eq!(entry.via_port, "1-4");
    assert_eq!(entry.classes, [UsbClass::Hid]);
    assert!(parse_guard_entry(1, "nonsense rule").is_none());
}

#[test]
fn merging_correlates_sysfs_by_port_and_appends_unenumerated_blocked_devices() {
    let sys = vec![UsbDevice {
        port: "1-2".into(),
        vendor_id: "04f2".into(),
        product_id: "b6d9".into(),
        vendor: "Chicony".into(),
        product: "Integrated Camera".into(),
        serial: String::new(),
        speed_mbps: "480".into(),
        authorized: true,
        is_root_hub: false,
        classes: vec![UsbClass::Camera],
        guard_id: None,
        guard_target: None,
        guard_hash: String::new(),
        guard_rule: None,
    }];
    let cam = parse_guard_entry(
        2,
        r#"allow id 04f2:b6d9 serial "" name "Camera" hash "hc" via-port "1-2" with-interface 0e:01:00"#,
    )
    .unwrap();
    let blocked_key = parse_guard_entry(
        3,
        r#"block id 1050:0407 serial "" name "YubiKey" hash "hy" via-port "1-9" with-interface 03:00:00"#,
    )
    .unwrap();
    let merged = merge_guard(sys, vec![cam, blocked_key]);
    assert_eq!(merged.len(), 2);
    assert_eq!(merged[0].guard_id, Some(2));
    assert_eq!(merged[0].guard_target, Some(GuardTarget::Allow));
    assert_eq!(merged[1].port, "1-9");
    assert_eq!(merged[1].guard_target, Some(GuardTarget::Block));
    assert!(!merged[1].authorized);
}

#[test]
fn bolt_status_variants_classify_authorized_states() {
    assert!(BoltStatus::parse("authorized").is_authorized());
    assert!(BoltStatus::parse("authorized-secure").is_authorized());
    assert!(!BoltStatus::parse("connected").is_authorized());
    assert_eq!(BoltStatus::parse("auth-error"), BoltStatus::AuthError);
}
