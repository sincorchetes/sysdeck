//! Tests for formatting (plain and LUKS2), partition tables, creating partitions in free space,
//! resizing, and deleting partitions with typed device-name confirmation and TargetGuard pinning.

use crossterm::event::KeyCode;
use sysdeck_panel::PanelView;

use super::{
    tests::{BLK_SDB, BLK_SDB1, key, panel, press, screen, sent, type_in},
    *,
};
use crate::{
    model::{ALIGN, FsKind, TableKind},
    storage::TargetGuard,
};

fn sdb1_guard() -> TargetGuard {
    TargetGuard {
        device: "/dev/sdb1".into(),
        uuid: "usb-uuid-1".into(),
        size: 50 * ALIGN,
    }
}

#[test]
fn plain_and_encrypted_formatting_require_matching_passphrases_and_typed_device_name() {
    let mut p = panel();
    for _ in 0..5 {
        press(&mut p, 'j');
    }
    press(&mut p, 'F');
    assert!(p.captures_text());
    key(&mut p, KeyCode::Right);
    key(&mut p, KeyCode::Tab);
    type_in(&mut p, "VAULT");
    key(&mut p, KeyCode::Tab);
    press(&mut p, ' ');
    key(&mut p, KeyCode::Enter);
    assert!(screen(&mut p).contains("Proceed to type sdb1"));
    press(&mut p, 'y');

    assert!(p.captures_text());
    type_in(&mut p, "alpha");
    key(&mut p, KeyCode::Enter);
    type_in(&mut p, "beta");
    key(&mut p, KeyCode::Enter);
    assert!(!p.captures_text() && sent(&mut p).is_empty());
    assert!(p.notice.as_ref().unwrap().0.contains("did not match"));

    press(&mut p, 'F');
    key(&mut p, KeyCode::Right);
    key(&mut p, KeyCode::Tab);
    type_in(&mut p, "VAULT");
    key(&mut p, KeyCode::Tab);
    press(&mut p, ' ');
    key(&mut p, KeyCode::Enter);
    press(&mut p, 'y');
    type_in(&mut p, "my-secret");
    key(&mut p, KeyCode::Enter);
    type_in(&mut p, "my-secret");
    key(&mut p, KeyCode::Enter);

    assert!(p.captures_text());
    type_in(&mut p, "sdb");
    key(&mut p, KeyCode::Enter);
    assert!(sent(&mut p).is_empty());
    assert!(p.notice.as_ref().unwrap().0.contains("nothing was changed"));

    press(&mut p, 'F');
    key(&mut p, KeyCode::Enter);
    press(&mut p, 'y');
    type_in(&mut p, "sdb1");
    key(&mut p, KeyCode::Enter);
    assert_eq!(
        sent(&mut p),
        [Action::Format {
            block: BLK_SDB1.into(),
            fs: FsKind::Ext4,
            label: String::new(),
            passphrase: None,
            guard: sdb1_guard(),
        }]
    );
}

#[test]
fn creating_a_partition_in_free_space_and_deleting_a_partition_work_with_guards() {
    let mut p = panel();
    key(&mut p, KeyCode::End);
    press(&mut p, 'n');
    assert!(p.captures_text());
    for _ in 0..3 {
        key(&mut p, KeyCode::Backspace);
    }
    type_in(&mut p, "32M");
    key(&mut p, KeyCode::Enter);
    assert!(screen(&mut p).contains("Create 32.0 MiB ext4 partition on sdb?"));
    press(&mut p, 'y');
    assert_eq!(
        sent(&mut p),
        [Action::CreatePartition {
            disk: BLK_SDB.into(),
            offset: 101 * ALIGN,
            size: 32 * ALIGN,
            fs: FsKind::Ext4,
            label: String::new(),
            passphrase: None,
        }]
    );

    key(&mut p, KeyCode::Home);
    for _ in 0..5 {
        press(&mut p, 'j');
    }
    press(&mut p, 'x');
    assert!(screen(&mut p).contains("Type sdb1 to DELETE"));
    type_in(&mut p, "sdb1");
    key(&mut p, KeyCode::Enter);
    assert_eq!(
        sent(&mut p),
        [Action::DeletePartition {
            partition: BLK_SDB1.into(),
            guard: sdb1_guard(),
        }]
    );
}

#[test]
fn new_partition_table_requires_unused_disk_and_typed_disk_name() {
    let mut p = panel();
    press(&mut p, 'j');
    press(&mut p, 't');
    assert!(!p.captures_text());
    assert!(p.notice.as_ref().unwrap().0.contains("critical path"));

    for _ in 0..3 {
        press(&mut p, 'j');
    }
    press(&mut p, 't');
    assert!(p.captures_text());
    key(&mut p, KeyCode::Enter);
    press(&mut p, 'y');
    assert!(screen(&mut p).contains("Type sdb to WIPE"));
    type_in(&mut p, "sdb");
    key(&mut p, KeyCode::Enter);
    assert_eq!(
        sent(&mut p),
        [Action::CreateTable {
            disk: BLK_SDB.into(),
            kind: TableKind::Gpt,
            guard: TargetGuard {
                device: "/dev/sdb".into(),
                uuid: String::new(),
                size: 200 * ALIGN,
            },
        }]
    );
}

#[test]
fn resizing_shrinks_unmounted_ext4_partition() {
    let mut p = panel();
    for _ in 0..5 {
        press(&mut p, 'j');
    }
    press(&mut p, 'z');
    assert!(p.captures_text());
    for _ in 0..3 {
        key(&mut p, KeyCode::Backspace);
    }
    type_in(&mut p, "30M");
    key(&mut p, KeyCode::Enter);
    press(&mut p, 'y');
    assert_eq!(
        sent(&mut p),
        [Action::ResizePartition {
            partition: BLK_SDB1.into(),
            current_size: 50 * ALIGN,
            new_size: 30 * ALIGN,
            has_filesystem: true,
            guard: sdb1_guard(),
        }]
    );
}

#[test]
fn anomalous_deep_partition_chain_terminates_at_max_tree_depth() {
    let mut blocks = vec![super::tests::base_block(
        "/b/root",
        "/dev/sdz",
        super::tests::DRV_USB,
        100 * ALIGN,
    )];
    for i in 1..=12_u32 {
        let mut child = super::tests::base_block(
            &format!("/b/p{i}"),
            &format!("/dev/sdz{i}"),
            super::tests::DRV_USB,
            10 * ALIGN,
        );
        let parent = if i == 1 {
            "/b/root".to_owned()
        } else {
            format!("/b/p{}", i - 1)
        };
        child.partition = Some(crate::model::PartitionInfo {
            number: i,
            offset: ALIGN,
            size: 10 * ALIGN,
            name: String::new(),
            part_uuid: String::new(),
            table_block: parent,
            is_container: false,
        });
        blocks.push(child);
    }
    let snap = Snapshot {
        drives: Vec::new(),
        blocks,
    };
    let listed = rows::rows(&snap);
    assert_eq!(listed.len(), 9, "root (depth 0) + 8 nested levels");
}

#[test]
fn a_member_of_a_zfs_pool_is_not_mounted_and_says_where_it_is_managed() {
    let mut p = panel();
    p.snapshot
        .as_mut()
        .unwrap()
        .blocks
        .iter_mut()
        .find(|block| block.object_path == BLK_SDB1)
        .unwrap()
        .id_type = "zfs_member".into();
    for _ in 0..5 {
        press(&mut p, 'j');
    }
    press(&mut p, 'm');
    assert!(sent(&mut p).is_empty());
    assert!(p.notice.as_ref().unwrap().0.contains("Volumes panel"));
}
