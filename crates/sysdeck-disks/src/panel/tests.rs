use std::sync::Arc;

use crossterm::event::KeyCode;
use ratatui::{Terminal, backend::TestBackend};
use sysdeck_panel::{Focus, PanelView};

use super::*;
use crate::{
    job::tests_support::Fake,
    model::{ALIGN, Block, Drive, PartitionInfo, Smart, Space},
};

pub(super) const DRV_SYS: &str = "/org/freedesktop/UDisks2/drives/NVMe_0";
pub(super) const DRV_USB: &str = "/org/freedesktop/UDisks2/drives/USB_1";
pub(super) const BLK_NVME: &str = "/org/freedesktop/UDisks2/block_devices/nvme0n1";
pub(super) const BLK_ROOT: &str = "/org/freedesktop/UDisks2/block_devices/nvme0n1p1";
pub(super) const BLK_SDB: &str = "/org/freedesktop/UDisks2/block_devices/sdb";
pub(super) const BLK_SDB1: &str = "/org/freedesktop/UDisks2/block_devices/sdb1";
pub(super) const BLK_SDB2: &str = "/org/freedesktop/UDisks2/block_devices/sdb2";

pub(super) fn base_block(path: &str, dev: &str, drive: &str, size: u64) -> Block {
    Block {
        object_path: path.into(),
        device: dev.into(),
        drive: Some(drive.into()),
        size,
        read_only: false,
        hint_system: false,
        id_usage: String::new(),
        id_type: String::new(),
        label: String::new(),
        uuid: String::new(),
        table_type: None,
        partition: None,
        has_filesystem: false,
        mounts: Vec::new(),
        space: None,
        has_swap: false,
        swap_active: false,
        is_encrypted: false,
        cleartext: None,
        crypto_backing: None,
    }
}

pub(super) fn snapshot() -> Snapshot {
    let sys_drive = Drive {
        object_path: DRV_SYS.into(),
        model: "Samsung 990".into(),
        serial: "S1".into(),
        revision: "1.0".into(),
        size: 1000 * ALIGN,
        bus: "nvme".into(),
        removable: false,
        can_power_off: false,
        rotation_rate: 0,
        smart_supported: true,
        smart: Some(Smart {
            failing: false,
            temperature_c: Some(38),
            power_on_hours: Some(500),
            bad_sectors: Some(0),
            wear_percent: Some(1),
            updated: Some(1_700_000_000),
        }),
    };
    let usb_drive = Drive {
        object_path: DRV_USB.into(),
        model: "SanDisk USB".into(),
        serial: "U2".into(),
        revision: "1.0".into(),
        size: 200 * ALIGN,
        bus: "usb".into(),
        removable: true,
        can_power_off: true,
        rotation_rate: 0,
        smart_supported: false,
        smart: None,
    };

    let mut nvme = base_block(BLK_NVME, "/dev/nvme0n1", DRV_SYS, 1000 * ALIGN);
    nvme.table_type = Some("gpt".into());

    let mut root = base_block(BLK_ROOT, "/dev/nvme0n1p1", DRV_SYS, 998 * ALIGN);
    root.id_usage = "filesystem".into();
    root.id_type = "ext4".into();
    root.uuid = "root-uuid-1".into();
    root.has_filesystem = true;
    root.mounts = vec!["/".into()];
    root.space = Some(Space {
        total: 998 * ALIGN,
        available: 499 * ALIGN,
    });
    root.partition = Some(PartitionInfo {
        number: 1,
        offset: ALIGN,
        size: 998 * ALIGN,
        name: "root".into(),
        part_uuid: "p1".into(),
        table_block: BLK_NVME.into(),
        is_container: false,
    });

    let mut sdb = base_block(BLK_SDB, "/dev/sdb", DRV_USB, 200 * ALIGN);
    sdb.table_type = Some("gpt".into());

    let mut sdb1 = base_block(BLK_SDB1, "/dev/sdb1", DRV_USB, 50 * ALIGN);
    sdb1.id_usage = "filesystem".into();
    sdb1.id_type = "ext4".into();
    sdb1.label = "BACKUP".into();
    sdb1.uuid = "usb-uuid-1".into();
    sdb1.has_filesystem = true;
    sdb1.partition = Some(PartitionInfo {
        number: 1,
        offset: ALIGN,
        size: 50 * ALIGN,
        name: "backup".into(),
        part_uuid: "p-usb1".into(),
        table_block: BLK_SDB.into(),
        is_container: false,
    });

    let mut sdb2 = base_block(BLK_SDB2, "/dev/sdb2", DRV_USB, 50 * ALIGN);
    sdb2.id_usage = "crypto".into();
    sdb2.id_type = "crypto_LUKS".into();
    sdb2.uuid = "luks-uuid-2".into();
    sdb2.is_encrypted = true;
    sdb2.partition = Some(PartitionInfo {
        number: 2,
        offset: 51 * ALIGN,
        size: 50 * ALIGN,
        name: "vault".into(),
        part_uuid: "p-usb2".into(),
        table_block: BLK_SDB.into(),
        is_container: false,
    });

    Snapshot {
        drives: vec![sys_drive, usb_drive],
        blocks: vec![nvme, root, sdb, sdb1, sdb2],
    }
}

pub(super) fn panel() -> DisksPanel {
    let mut p = DisksPanel::with(Arc::new(Fake::default()));
    p.apply(Box::new(Message::Snapshot(Ok(snapshot()))));
    p
}

pub(super) fn press(panel: &mut DisksPanel, c: char) {
    panel.handle_key(KeyCode::Char(c), Focus::Work);
}

pub(super) fn key(panel: &mut DisksPanel, code: KeyCode) {
    panel.handle_key(code, Focus::Work);
}

pub(super) fn type_in(panel: &mut DisksPanel, text: &str) {
    text.chars().for_each(|c| press(panel, c));
}

pub(super) fn sent(panel: &mut DisksPanel) -> Vec<Action> {
    std::iter::from_fn(|| panel.waiting.as_mut()?.try_recv().ok()).collect()
}

pub(super) fn screen(panel: &mut DisksPanel) -> String {
    let mut terminal = Terminal::new(TestBackend::new(110, 32)).unwrap();
    terminal.draw(|f| panel.draw(f, f.area())).unwrap();
    terminal.backend().to_string()
}

#[test]
fn tree_orders_drives_disks_partitions_and_free_space_gaps() {
    let mut p = panel();
    let keys: Vec<Key> = p.rows().iter().map(Row::key).collect();
    assert_eq!(
        keys,
        [
            Key::Drive(DRV_SYS.into()),
            Key::Block(BLK_NVME.into()),
            Key::Block(BLK_ROOT.into()),
            Key::Drive(DRV_USB.into()),
            Key::Block(BLK_SDB.into()),
            Key::Block(BLK_SDB1.into()),
            Key::Block(BLK_SDB2.into()),
            Key::Gap(BLK_SDB.into(), 101 * ALIGN),
        ]
    );
    let rendered = screen(&mut p);
    for expected in [
        "Samsung 990",
        "[SMART OK]",
        "nvme0n1p1",
        "50%",
        "SanDisk USB",
        "BACKUP",
        "[LUKS locked]",
        "Free space",
    ] {
        assert!(
            rendered.contains(expected),
            "missing {expected} in:\n{rendered}"
        );
    }
}

#[test]
fn critical_root_refuses_unmount_while_usb_partition_mounts_and_ejects_when_free() {
    let mut p = panel();
    // Move to nvme0n1p1 (index 2, mounted at `/`).
    press(&mut p, 'j');
    press(&mut p, 'j');
    press(&mut p, 'u');
    assert!(sent(&mut p).is_empty());
    assert!(p.notice.as_ref().unwrap().0.contains("critical path"));

    // Move to sdb1 (index 5, unmounted) and mount it.
    for _ in 0..3 {
        press(&mut p, 'j');
    }
    press(&mut p, 'm');
    assert_eq!(
        sent(&mut p),
        [Action::Mount {
            block: BLK_SDB1.into()
        }]
    );

    // Move up to SanDisk USB drive (index 3) and power off (all its partitions are unmounted).
    press(&mut p, 'k');
    press(&mut p, 'k');
    press(&mut p, 'p');
    assert_eq!(
        sent(&mut p),
        [Action::PowerOff {
            drive: DRV_USB.into()
        }]
    );
}

#[test]
fn luks_partition_prompts_for_passphrase_and_redacts_debug_output() {
    let mut p = panel();
    // Move to sdb2 (index 6, LUKS locked).
    for _ in 0..6 {
        press(&mut p, 'j');
    }
    press(&mut p, 'l');
    assert!(p.captures_text());
    type_in(&mut p, "correct-horse");
    key(&mut p, KeyCode::Enter);
    let actions = sent(&mut p);
    assert_eq!(
        actions,
        [Action::Unlock {
            block: BLK_SDB2.into(),
            passphrase: "correct-horse".into(),
        }]
    );
    let dbg = format!("{:?}", actions[0]);
    assert!(
        !dbg.contains("correct-horse") && dbg.contains("***"),
        "{dbg}"
    );
}

#[test]
fn nixos_snippet_is_generated_for_mounted_and_luks_blocks() {
    let mut p = panel();
    p.declarative = true;
    press(&mut p, 'j');
    press(&mut p, 'j');
    let root_nix = p.nixos().unwrap();
    assert!(root_nix.contains("fileSystems.\"/\""), "{root_nix}");
    for _ in 0..4 {
        press(&mut p, 'j');
    }
    let luks_nix = p.nixos().unwrap();
    assert!(
        luks_nix.contains("boot.initrd.luks.devices.luks-luks-uuid-2"),
        "{luks_nix}"
    );
}
