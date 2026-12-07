//! Tests for formatting (plain and LUKS2), partition tables, creating partitions in free space,
//! resizing, and deleting partitions with typed device-name confirmation.

use crossterm::event::KeyCode;
use sysdeck_panel::PanelView;

use super::{
    tests::{BLK_SDB, BLK_SDB1, key, panel, press, screen, sent, type_in},
    *,
};
use crate::model::{ALIGN, FsKind, TableKind};

#[test]
fn plain_and_encrypted_formatting_require_matching_passphrases_and_typed_device_name() {
    let mut p = panel();
    // Move to sdb1 (index 5, unmounted ext4).
    for _ in 0..5 {
        press(&mut p, 'j');
    }
    press(&mut p, 'F');
    assert!(p.captures_text());
    // Choose btrfs (Right once), enter label "VAULT", toggle Encrypt (LUKS2) on.
    key(&mut p, KeyCode::Right);
    key(&mut p, KeyCode::Tab);
    type_in(&mut p, "VAULT");
    key(&mut p, KeyCode::Tab);
    press(&mut p, ' ');
    key(&mut p, KeyCode::Enter);
    assert!(screen(&mut p).contains("Proceed to type sdb1"));
    press(&mut p, 'y');

    // Now in double SecretForm: first test mismatched passphrases!
    assert!(p.captures_text());
    type_in(&mut p, "alpha");
    key(&mut p, KeyCode::Enter);
    type_in(&mut p, "beta");
    key(&mut p, KeyCode::Enter);
    assert!(!p.captures_text() && sent(&mut p).is_empty());
    assert!(p.notice.as_ref().unwrap().0.contains("did not match"));

    // Repeat with matching passphrases -> transitions to ConfirmName (`LineForm`)!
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

    // Wrong device name cancels without formatting!
    assert!(p.captures_text());
    type_in(&mut p, "sdb");
    key(&mut p, KeyCode::Enter);
    assert!(sent(&mut p).is_empty());
    assert!(p.notice.as_ref().unwrap().0.contains("nothing was changed"));

    // Plain format with exact device name `sdb1` succeeds!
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
        }]
    );
}

#[test]
fn creating_a_partition_in_free_space_and_deleting_a_partition_work_with_guards() {
    let mut p = panel();
    // Move to Free space on sdb (last row, index 7: offset 101 MiB, size 98 MiB).
    key(&mut p, KeyCode::End);
    press(&mut p, 'n');
    assert!(p.captures_text());
    // Clear "max" and type "32M".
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

    // Move to sdb1 (index 5) and delete it after typing `sdb1`.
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
        }]
    );
}

#[test]
fn new_partition_table_requires_unused_disk_and_typed_disk_name() {
    let mut p = panel();
    // nvme0n1 (index 1) has `/` mounted on nvme0n1p1 -> refused!
    press(&mut p, 'j');
    press(&mut p, 't');
    assert!(!p.captures_text());
    assert!(p.notice.as_ref().unwrap().0.contains("critical path"));

    // sdb (index 4) has all partitions unmounted and locked -> allowed after typing `sdb`!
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
        }]
    );
}

#[test]
fn resizing_shrinks_unmounted_ext4_partition() {
    let mut p = panel();
    // Move to sdb1 (index 5, 50 MiB ext4).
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
        }]
    );
}
