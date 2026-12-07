use super::*;

fn sample_device(flags: u64) -> FirmwareDevice {
    FirmwareDevice {
        device_id: "0123456789abcdef0123456789abcdef01234567".into(),
        name: "System Firmware".into(),
        vendor: "Framework".into(),
        summary: "UEFI BIOS".into(),
        plugin: "uefi_capsule".into(),
        version: "03.05".into(),
        bootloader_version: String::new(),
        lowest_version: "03.03".into(),
        flags,
        update_error: String::new(),
        upgrades: Vec::new(),
    }
}

#[test]
fn device_flags_display_names_and_refreshable_remotes_behave_consistently() {
    let dev = sample_device(
        FLAG_INTERNAL | FLAG_UPDATABLE | FLAG_REQUIRE_AC | FLAG_NEEDS_REBOOT | FLAG_SIGNED_PAYLOAD,
    );
    assert_eq!(dev.display_name(), "Framework System Firmware");
    assert_eq!(dev.short_id(), "01234567");
    assert!(dev.is_internal() && dev.is_updatable() && dev.requires_ac());
    assert!(dev.needs_reboot() && dev.signed_payload() && !dev.is_locked());

    let r_lvfs = Remote {
        id: "lvfs".into(),
        title: "Linux Vendor Firmware Service".into(),
        kind: REMOTE_KIND_DOWNLOAD,
        enabled: true,
        metadata_uri: "https://cdn.fwupd.org/downloads/firmware.xml.zst".into(),
        signature_uri: "https://cdn.fwupd.org/downloads/firmware.xml.zst.jcat".into(),
        updated_epoch: Some(1_700_000_000),
    };
    let r_disabled = Remote {
        enabled: false,
        ..r_lvfs.clone()
    };
    let snap = Snapshot {
        daemon: DaemonInfo::default(),
        devices: vec![dev],
        remotes: vec![r_lvfs, r_disabled],
    };
    assert!(snap.remotes[0].can_refresh() && !snap.remotes[1].can_refresh());
    assert!(
        snap.device("0123456789abcdef0123456789abcdef01234567")
            .is_some()
    );
    assert_eq!(clean("BIOS\x1b[31m\n1.0"), "BIOS?[31m?1.0");
}
