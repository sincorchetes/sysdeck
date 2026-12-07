use std::sync::Arc;

use crossterm::event::KeyCode;
use ratatui::{Terminal, backend::TestBackend};
use sysdeck_panel::{Focus, PanelView};

use super::*;
use crate::{
    job::tests_support::Fake,
    model::{
        DaemonInfo, FLAG_INTERNAL, FLAG_LOCKED, FLAG_NEEDS_ACTIVATION, FLAG_NEEDS_REBOOT,
        FLAG_REQUIRE_AC, FLAG_UPDATABLE, FirmwareDevice, REMOTE_KIND_DOWNLOAD, Release, Remote,
    },
    safety::DevicePin,
};

const DEV_ID: &str = "0123456789abcdef0123456789abcdef01234567";
const CAB_URL: &str = "https://cdn.fwupd.org/downloads/bios-03.06.cab";

fn snapshot(on_battery: bool, only_trusted: bool) -> Snapshot {
    let dev = FirmwareDevice {
        device_id: DEV_ID.into(),
        name: "System Firmware".into(),
        vendor: "Framework".into(),
        summary: "UEFI BIOS".into(),
        plugin: "uefi_capsule".into(),
        version: "03.05".into(),
        bootloader_version: String::new(),
        lowest_version: "03.03".into(),
        flags: FLAG_INTERNAL | FLAG_UPDATABLE | FLAG_REQUIRE_AC | FLAG_NEEDS_REBOOT,
        update_error: String::new(),
        upgrades: vec![Release {
            version: "03.06".into(),
            summary: "Security update".into(),
            remote_id: "lvfs".into(),
            download_uri: CAB_URL.into(),
            size: 16 * 1024 * 1024,
            urgency: 3,
            trusted: true,
        }],
    };
    let remote = Remote {
        id: "lvfs".into(),
        title: "Linux Vendor Firmware Service".into(),
        kind: REMOTE_KIND_DOWNLOAD,
        enabled: true,
        metadata_uri: "https://cdn.fwupd.org/downloads/firmware.xml.zst".into(),
        signature_uri: "https://cdn.fwupd.org/downloads/firmware.xml.zst.jcat".into(),
        updated_epoch: None,
    };
    Snapshot {
        daemon: DaemonInfo {
            version: "2.1.10".into(),
            only_trusted,
            on_battery,
            battery_level: 85,
            battery_threshold: 25,
            ..DaemonInfo::default()
        },
        devices: vec![dev],
        remotes: vec![remote],
    }
}

fn panel(on_battery: bool, only_trusted: bool) -> FirmwarePanel {
    let mut p = FirmwarePanel::with(Arc::new(Fake::default()));
    p.apply(Box::new(Message::Snapshot(Ok(snapshot(
        on_battery,
        only_trusted,
    )))));
    p
}

fn press(panel: &mut FirmwarePanel, c: char) {
    panel.handle_key(KeyCode::Char(c), Focus::Work);
}

fn key(panel: &mut FirmwarePanel, code: KeyCode) {
    panel.handle_key(code, Focus::Work);
}

fn type_in(panel: &mut FirmwarePanel, text: &str) {
    text.chars().for_each(|c| press(panel, c));
}

fn sent(panel: &mut FirmwarePanel) -> Vec<Action> {
    std::iter::from_fn(|| panel.waiting.as_mut()?.try_recv().ok()).collect()
}

fn screen(panel: &mut FirmwarePanel) -> String {
    let mut terminal = Terminal::new(TestBackend::new(115, 32)).unwrap();
    terminal.draw(|f| panel.draw(f, f.area())).unwrap();
    terminal.backend().to_string()
}

#[test]
fn battery_blocks_ac_required_upgrade_while_ac_prompts_with_reboot_warning() {
    let mut on_bat = panel(true, true);
    assert!(screen(&mut on_bat).contains("[on battery]"));
    press(&mut on_bat, 'U');
    assert!(!on_bat.captures_text() && sent(&mut on_bat).is_empty());
    assert!(on_bat.notice.as_ref().unwrap().0.contains("AC mains power"));

    let mut on_ac = panel(false, true);
    press(&mut on_ac, 'r');
    assert_eq!(sent(&mut on_ac), [Action::RefreshMetadata]);

    press(&mut on_ac, 'U');
    assert!(screen(&mut on_ac).contains("reboot required afterwards"));
    press(&mut on_ac, 'y');
    assert_eq!(
        sent(&mut on_ac),
        [Action::Upgrade {
            pin: DevicePin {
                device_id: DEV_ID.into(),
                current_version: "03.05".into(),
            },
            download_uri: CAB_URL.into(),
        }]
    );
}

#[test]
fn local_cab_and_untrusted_daemon_require_typing_short_device_id() {
    let mut untrusted = panel(false, false);
    assert!(screen(&mut untrusted).contains("[UNTRUSTED ALLOWED]"));
    press(&mut untrusted, 'U');
    assert!(untrusted.captures_text());
    type_in(&mut untrusted, "wrong");
    key(&mut untrusted, KeyCode::Enter);
    assert!(sent(&mut untrusted).is_empty());
    assert!(
        untrusted
            .notice
            .as_ref()
            .unwrap()
            .0
            .contains("expected 01234567")
    );

    let mut p = panel(false, true);
    press(&mut p, 'f');
    type_in(&mut p, "/home/ana/bios.cab");
    key(&mut p, KeyCode::Enter);
    assert!(p.captures_text());
    type_in(&mut p, "01234567");
    key(&mut p, KeyCode::Enter);
    assert_eq!(
        sent(&mut p),
        [Action::InstallLocal {
            pin: DevicePin {
                device_id: DEV_ID.into(),
                current_version: "03.05".into(),
            },
            cab_path: "/home/ana/bios.cab".into(),
        }]
    );
}

#[test]
fn nixos_snippet_renders_fwupd_service_enable() {
    let mut p = panel(false, true);
    assert_eq!(p.nixos(), None);
    p.declarative = true;
    assert!(p.nixos().unwrap().contains("services.fwupd.enable = true;"));
}

#[test]
fn cancel_and_version_drift_during_confirm_id_abort_cleanly() {
    let mut p = panel(false, false);
    press(&mut p, 'U');
    key(&mut p, KeyCode::Esc);
    assert!(sent(&mut p).is_empty());
    assert!(p.notice.as_ref().unwrap().0.contains("Cancelled"));

    press(&mut p, 'U');
    type_in(&mut p, "01234567");
    let mut drifted = snapshot(false, false);
    drifted.devices[0].version = "03.06".into();
    p.apply(Box::new(Message::Snapshot(Ok(drifted))));
    key(&mut p, KeyCode::Enter);
    assert!(sent(&mut p).is_empty());
    assert!(
        p.notice
            .as_ref()
            .unwrap()
            .0
            .contains("changed or disappeared")
    );
}

#[test]
fn activate_unlock_verify_and_clear_error_dispatch_safely() {
    let mut p = panel(false, true);
    let mut snap = snapshot(false, true);
    snap.devices[0].flags |= FLAG_LOCKED | FLAG_NEEDS_ACTIVATION;
    snap.devices[0].update_error = "capsule failed".into();
    p.apply(Box::new(Message::Snapshot(Ok(snap))));

    press(&mut p, 'a');
    press(&mut p, 'y');
    press(&mut p, 'u');
    press(&mut p, 'y');
    press(&mut p, 'v');
    press(&mut p, 'c');

    let pin = DevicePin {
        device_id: DEV_ID.into(),
        current_version: "03.05".into(),
    };
    assert_eq!(
        sent(&mut p),
        [
            Action::Activate { pin: pin.clone() },
            Action::Unlock { pin },
            Action::Verify {
                device_id: DEV_ID.into()
            },
            Action::ClearResults {
                device_id: DEV_ID.into()
            },
        ]
    );
}
