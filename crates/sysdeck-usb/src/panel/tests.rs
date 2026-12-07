use std::sync::Arc;

use crossterm::event::KeyCode;
use ratatui::{Terminal, backend::TestBackend};
use sysdeck_panel::{Focus, PanelView};

use super::*;
use crate::{
    job::tests_support::Fake,
    model::{BoltDevice, BoltState, BoltStatus, GuardTarget, UsbClass, UsbDevice, UsbGuardState},
    safety::{BoltPin, UsbGuardPin},
};

fn usb_dev(port: &str, vid: &str, pid: &str, name: &str, cls: UsbClass, gid: u32) -> UsbDevice {
    UsbDevice {
        port: port.into(),
        vendor_id: vid.into(),
        product_id: pid.into(),
        vendor: String::new(),
        product: name.into(),
        serial: String::new(),
        speed_mbps: "480".into(),
        authorized: true,
        is_root_hub: port.starts_with("usb"),
        classes: vec![cls],
        guard_id: Some(gid),
        guard_target: Some(GuardTarget::Allow),
        guard_hash: format!("h{gid}"),
        guard_rule: None,
    }
}

fn snapshot() -> Snapshot {
    let bolt_host = BoltDevice {
        object_path: "/org/freedesktop/bolt/devices/00000001".into(),
        uid: "00000001".into(),
        name: "Host Controller".into(),
        vendor: "Intel".into(),
        is_host: true,
        status: BoltStatus::Authorized,
        stored: false,
        policy: "default".into(),
        generation: 4,
    };
    let bolt_dock = BoltDevice {
        object_path: "/org/freedesktop/bolt/devices/aabbccdd".into(),
        uid: "aabbccdd".into(),
        name: "TB4 Dock".into(),
        vendor: "CalDigit".into(),
        is_host: false,
        status: BoltStatus::Connected,
        stored: false,
        policy: "default".into(),
        generation: 4,
    };
    Snapshot {
        usb: vec![
            usb_dev("usb1", "1d6b", "0002", "xHCI Root Hub", UsbClass::Hub, 1),
            usb_dev("1-2", "046d", "c52b", "Keyboard", UsbClass::Hid, 2),
            usb_dev("1-3", "04f2", "b6d9", "Webcam", UsbClass::Camera, 3),
        ],
        usbguard: UsbGuardState::Active,
        bolt: BoltState::Active {
            security_level: "user".into(),
            auth_mode: "enabled".into(),
            iommu: Some(false),
            devices: vec![bolt_host, bolt_dock],
        },
    }
}

fn panel() -> UsbPanel {
    let mut p = UsbPanel::with(Arc::new(Fake::default()));
    p.apply(Box::new(Message::Snapshot(Ok(snapshot()))));
    p
}

fn press(panel: &mut UsbPanel, c: char) {
    panel.handle_key(KeyCode::Char(c), Focus::Work);
}

fn key(panel: &mut UsbPanel, code: KeyCode) {
    panel.handle_key(code, Focus::Work);
}

fn type_in(panel: &mut UsbPanel, text: &str) {
    text.chars().for_each(|c| press(panel, c));
}

fn sent(panel: &mut UsbPanel) -> Vec<Action> {
    std::iter::from_fn(|| panel.waiting.as_mut()?.try_recv().ok()).collect()
}

fn screen(panel: &mut UsbPanel) -> String {
    let mut terminal = Terminal::new(TestBackend::new(110, 32)).unwrap();
    terminal.draw(|f| panel.draw(f, f.area())).unwrap();
    terminal.backend().to_string()
}

#[test]
fn root_hub_cannot_be_blocked_hid_demands_typed_id_and_camera_blocks_on_yes() {
    let mut p = panel();
    assert!(screen(&mut p).contains("USBGuard active"));

    // Row 0 is `usb1` root hub: refused!
    press(&mut p, 'b');
    assert!(!p.captures_text() && sent(&mut p).is_empty());
    assert!(p.notice.as_ref().unwrap().0.contains("root hub"));

    // Row 1 is HID Keyboard (`046d:c52b`): test Esc cancel, wrong ID, disappearance, then valid ID!
    press(&mut p, 'j');
    press(&mut p, 'b');
    assert!(p.captures_text());
    key(&mut p, KeyCode::Esc);
    assert!(!p.captures_text() && sent(&mut p).is_empty());
    assert!(p.notice.as_ref().unwrap().0.contains("Cancelled"));

    press(&mut p, 'b');
    type_in(&mut p, "wrong");
    key(&mut p, KeyCode::Enter);
    assert!(sent(&mut p).is_empty());
    assert!(p.notice.as_ref().unwrap().0.contains("expected 046d:c52b"));

    // If the device unplugs while the confirmation box is open, submitting reports disconnection!
    press(&mut p, 'b');
    let mut unplugged = snapshot();
    unplugged.usb.remove(1);
    p.apply(Box::new(Message::Snapshot(Ok(unplugged))));
    type_in(&mut p, "046d:c52b");
    key(&mut p, KeyCode::Enter);
    assert!(sent(&mut p).is_empty());
    assert!(p.notice.as_ref().unwrap().0.contains("disconnected"));

    // Restore snapshot and confirm typing `046d:c52b`.
    p.apply(Box::new(Message::Snapshot(Ok(snapshot()))));
    press(&mut p, 'b');
    type_in(&mut p, "046d:c52b");
    key(&mut p, KeyCode::Enter);
    assert_eq!(
        sent(&mut p),
        [Action::UsbPolicy {
            pin: UsbGuardPin {
                guard_id: 2,
                vendor_id: "046d".into(),
                product_id: "c52b".into(),
                hash: "h2".into(),
            },
            target: GuardTarget::Block,
            permanent: false,
        }]
    );

    // Row 2 is Webcam (`04f2:b6d9`): blocks with simple `y`, rejects only after typing `04f2:b6d9`.
    press(&mut p, 'j');
    press(&mut p, 'b');
    press(&mut p, 'y');
    assert_eq!(sent(&mut p).len(), 1);
    press(&mut p, 'R');
    type_in(&mut p, "04f2:b6d9");
    key(&mut p, KeyCode::Enter);
    assert_eq!(sent(&mut p).len(), 1);
}

#[test]
fn thunderbolt_host_is_protected_and_peripheral_authorizes_and_enrolls() {
    let mut p = panel();
    // Move to Bolt Host Controller (row 3): authorize/enroll/forget refused.
    for _ in 0..3 {
        press(&mut p, 'j');
    }
    press(&mut p, 'a');
    assert!(!p.captures_text());
    assert!(p.notice.as_ref().unwrap().0.contains("host controller"));

    // Move to TB4 Dock (row 4): IOMMU is off in fixture, so prompt warns about full DMA access!
    press(&mut p, 'j');
    assert!(screen(&mut p).contains("[DMA/IOMMU off]"));
    press(&mut p, 'a');
    assert!(screen(&mut p).contains("IOMMU DMA protection is OFF"));
    press(&mut p, 'y');
    press(&mut p, 'e');
    press(&mut p, 'y');
    let expected_pin = BoltPin {
        object_path: "/org/freedesktop/bolt/devices/aabbccdd".into(),
        uid: "aabbccdd".into(),
    };
    assert_eq!(
        sent(&mut p),
        [
            Action::BoltAuthorize {
                pin: expected_pin.clone()
            },
            Action::BoltEnroll { pin: expected_pin },
        ]
    );
}

#[test]
fn nixos_mode_renders_usbguard_and_bolt_configuration() {
    let mut p = panel();
    p.declarative = true;
    let nix = p.nixos().unwrap();
    assert!(nix.contains("services.usbguard.enable = true;"), "{nix}");
    assert!(nix.contains("services.hardware.bolt.enable = true;"));
}
