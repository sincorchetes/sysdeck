use super::*;
use crate::model::PartitionInfo;

fn block(path: &str, dev: &str) -> Block {
    Block {
        object_path: path.into(),
        device: dev.into(),
        drive: Some("/drv/1".into()),
        size: 100 * ALIGN,
        read_only: false,
        hint_system: false,
        id_usage: "filesystem".into(),
        id_type: "ext4".into(),
        label: String::new(),
        uuid: "1111-2222".into(),
        table_type: None,
        partition: None,
        has_filesystem: true,
        mounts: Vec::new(),
        space: None,
        has_swap: false,
        swap_active: false,
        is_encrypted: false,
        cleartext: None,
        crypto_backing: None,
    }
}

#[test]
fn critical_system_mounts_are_never_unmounted_or_formatted() {
    for mount in ["/", "/boot", "/nix/store", "/var"] {
        let mut root = block("/b/p1", "/dev/nvme0n1p1");
        root.mounts = vec![mount.into()];
        let snap = Snapshot {
            drives: Vec::new(),
            blocks: vec![root.clone()],
        };
        assert_eq!(check_unmount(&root), Err(Denial::CriticalMount));
        assert_eq!(check_format(&snap, &root), Err(Denial::CriticalMount));
    }
}

#[test]
fn mounted_swap_and_unlocked_luks_blocks_refuse_destructive_actions() {
    let mut disk = block("/b/sdb", "/dev/sdb");
    disk.table_type = Some("gpt".into());
    disk.has_filesystem = false;

    let mut luks = block("/b/sdb1", "/dev/sdb1");
    luks.is_encrypted = true;
    luks.cleartext = Some("/b/dm0".into());
    luks.partition = Some(PartitionInfo {
        number: 1,
        offset: ALIGN,
        size: 50 * ALIGN,
        name: String::new(),
        part_uuid: String::new(),
        table_block: "/b/sdb".into(),
        is_container: false,
    });
    let mut clear = block("/b/dm0", "/dev/dm-0");
    clear.crypto_backing = Some("/b/sdb1".into());
    clear.mounts = vec!["/run/media/ana/data".into()];

    let snap = Snapshot {
        drives: Vec::new(),
        blocks: vec![disk.clone(), luks.clone(), clear],
    };
    assert_eq!(check_lock(&snap, &luks), Err(Denial::InUse));
    assert_eq!(check_format(&snap, &luks), Err(Denial::InUse));
    assert_eq!(check_delete_partition(&snap, &luks), Err(Denial::InUse));
    assert_eq!(check_new_table(&snap, &disk), Err(Denial::InUse));
}

#[test]
fn shrinking_xfs_is_refused_while_ext4_shrink_and_xfs_grow_are_allowed() {
    let mut part = block("/b/sdb1", "/dev/sdb1");
    part.size = 50 * ALIGN;
    part.id_type = "xfs".into();
    part.partition = Some(PartitionInfo {
        number: 1,
        offset: ALIGN,
        size: 50 * ALIGN,
        name: String::new(),
        part_uuid: String::new(),
        table_block: "/b/sdb".into(),
        is_container: false,
    });
    let snap = Snapshot {
        drives: Vec::new(),
        blocks: vec![part.clone()],
    };
    assert_eq!(
        check_resize(&snap, &part, Some(20 * ALIGN)),
        Err(Denial::CannotShrinkXfs)
    );
    assert_eq!(check_resize(&snap, &part, Some(80 * ALIGN)), Ok(()));
    part.id_type = "ext4".into();
    let snap = Snapshot {
        drives: Vec::new(),
        blocks: vec![part.clone()],
    };
    assert_eq!(check_resize(&snap, &part, Some(20 * ALIGN)), Ok(()));
}

#[test]
fn labels_and_human_sizes_are_bounded_and_aligned() {
    assert!(valid_label(FsKind::Vfat, "USB_DATA"));
    assert!(!valid_label(FsKind::Vfat, "TOO_LONG_FAT32"));
    assert!(!valid_label(FsKind::Ext4, "bad/slash"));
    assert!(!valid_label(FsKind::Btrfs, "ctrl\x07char"));

    let max = 10 * 1024 * ALIGN; // 10 GiB
    assert_eq!(parse_size_bytes("", max), Some(max));
    assert_eq!(parse_size_bytes("max", max), Some(max));
    assert_eq!(parse_size_bytes("512M", max), Some(512 * ALIGN));
    assert_eq!(parse_size_bytes("2G", max), Some(2048 * ALIGN));
    assert_eq!(parse_size_bytes("1M", max), None, "below 4 MiB");
    assert_eq!(parse_size_bytes("20G", max), None, "above max");
}
