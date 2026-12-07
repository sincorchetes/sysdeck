use super::*;
use crate::model::{FLAG_LOCKED, FLAG_NEEDS_ACTIVATION, FLAG_REQUIRE_AC, FLAG_UPDATABLE};

fn dev(flags: u64, uri: &str) -> FirmwareDevice {
    FirmwareDevice {
        device_id: "0123456789abcdef0123456789abcdef01234567".into(),
        name: "System Firmware".into(),
        vendor: "Framework".into(),
        summary: String::new(),
        plugin: "uefi_capsule".into(),
        version: "03.05".into(),
        bootloader_version: String::new(),
        lowest_version: String::new(),
        flags,
        update_error: String::new(),
        upgrades: if uri.is_empty() {
            Vec::new()
        } else {
            vec![Release {
                version: "03.06".into(),
                summary: "Security fixes".into(),
                remote_id: "lvfs".into(),
                download_uri: uri.into(),
                size: 1024,
                urgency: 3,
                trusted: true,
            }]
        },
    }
}

#[test]
fn ac_power_low_battery_locked_and_non_https_urls_block_flashing() {
    let url = "https://cdn.fwupd.org/downloads/fw.cab";
    let d = dev(FLAG_UPDATABLE | FLAG_REQUIRE_AC, url);

    let mut daemon = DaemonInfo {
        on_battery: true,
        ..DaemonInfo::default()
    };
    assert_eq!(check_upgrade(&daemon, &d), Err(Denial::NeedsAcPower));

    daemon.on_battery = false;
    daemon.battery_level = 15;
    daemon.battery_threshold = 25;
    assert_eq!(
        check_upgrade(&daemon, &d),
        Err(Denial::LowBattery { level: 15, min: 25 })
    );

    daemon.battery_level = 80;
    assert!(check_upgrade(&daemon, &d).is_ok());

    let locked = dev(FLAG_UPDATABLE | FLAG_LOCKED, url);
    assert_eq!(check_upgrade(&daemon, &locked), Err(Denial::Locked));
    assert!(check_unlock(&locked).is_ok());

    let http_dev = dev(FLAG_UPDATABLE, "http://cdn.fwupd.org/fw.cab");
    assert_eq!(
        check_upgrade(&daemon, &http_dev),
        Err(Denial::InvalidHttpsUrl)
    );
}

#[test]
fn local_cab_paths_ids_and_activation_flags_are_validated() {
    let daemon = DaemonInfo::default();
    let mut d = dev(FLAG_UPDATABLE | FLAG_NEEDS_ACTIVATION, "");
    assert!(check_local_install(&daemon, &d, "/home/ana/Downloads/bios.CAB").is_ok());
    assert_eq!(
        check_local_install(&daemon, &d, "relative/bios.cab"),
        Err(Denial::InvalidLocalPath)
    );
    assert_eq!(
        check_local_install(&daemon, &d, "/home/ana/bios.zip"),
        Err(Denial::InvalidLocalPath)
    );
    assert!(check_activate(&d).is_ok());

    d.device_id = "bad/../id".into();
    assert_eq!(DevicePin::of(&d), Err(Denial::InvalidId));
}
