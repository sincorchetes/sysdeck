use super::*;
use crate::model::{ALIGN, FsKind, PartitionInfo};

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
fn transitive_luks_cleartext_mounts_propagate_critical_and_in_use_up_to_disk() {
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
        blocks: vec![disk.clone(), luks.clone(), clear.clone()],
    };
    assert_eq!(check_lock(&snap, &luks), Err(Denial::InUse));
    assert_eq!(check_format(&snap, &luks), Err(Denial::InUse));
    assert_eq!(check_delete_partition(&snap, &luks), Err(Denial::InUse));
    assert_eq!(check_new_table(&snap, &disk), Err(Denial::InUse));

    // When the nested LUKS cleartext holds `/nix`, the parent disk reports `CriticalMount`.
    clear.mounts = vec!["/nix".into()];
    let crit = Snapshot {
        drives: Vec::new(),
        blocks: vec![disk.clone(), luks.clone(), clear],
    };
    assert_eq!(check_new_table(&crit, &disk), Err(Denial::CriticalMount));
    assert_eq!(check_lock(&crit, &luks), Err(Denial::CriticalMount));
}

#[test]
fn mbr_tables_enforce_four_primary_slots_and_two_tib_ceiling() {
    let mut disk = block("/b/sda", "/dev/sda");
    disk.table_type = Some("dos".into());
    let mut blocks = vec![disk];
    for n in 1..=4_u32 {
        let mut p = block(&format!("/b/sda{n}"), &format!("/dev/sda{n}"));
        p.partition = Some(PartitionInfo {
            number: n,
            offset: u64::from(n) * 10 * ALIGN,
            size: 8 * ALIGN,
            name: String::new(),
            part_uuid: String::new(),
            table_block: "/b/sda".into(),
            is_container: false,
        });
        blocks.push(p);
    }
    let snap = Snapshot {
        drives: Vec::new(),
        blocks,
    };
    assert_eq!(
        check_create_partition(&snap, "/b/sda", 60 * ALIGN, 10 * ALIGN),
        Err(Denial::MbrLimit)
    );
    // Turning partition 4 into an extended container allows creating logical partitions inside it.
    let mut with_ext = snap.clone();
    if let Some(info) = &mut with_ext.blocks[4].partition {
        info.is_container = true;
        info.size = 50 * ALIGN;
    }
    assert_eq!(
        check_create_partition(&with_ext, "/b/sda", 45 * ALIGN, 10 * ALIGN),
        Ok(())
    );
    assert_eq!(
        check_create_partition(&with_ext, "/b/sda", MBR_MAX_BYTES, 10 * ALIGN),
        Err(Denial::MbrLimit)
    );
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

    let max = 10 * 1024 * ALIGN;
    assert_eq!(parse_size_bytes("", max), Some(max));
    assert_eq!(parse_size_bytes("max", max), Some(max));
    assert_eq!(parse_size_bytes("512M", max), Some(512 * ALIGN));
    assert_eq!(parse_size_bytes("2G", max), Some(2048 * ALIGN));
    assert_eq!(parse_size_bytes("1M", max), None);
    assert_eq!(parse_size_bytes("20G", max), None);
}

#[test]
fn cyclic_and_overdeep_dependency_graphs_terminate_and_fail_closed() {
    let mut a = block("/b/a", "/dev/dm-0");
    let mut b = block("/b/b", "/dev/dm-1");
    a.cleartext = Some("/b/b".into());
    b.cleartext = Some("/b/a".into());
    let cyclic = Snapshot {
        drives: Vec::new(),
        blocks: vec![a.clone(), b],
    };
    assert!(tree_has_critical_mount(&cyclic, &a));
    assert!(tree_in_use(&cyclic, &a));
    assert_eq!(check_format(&cyclic, &a), Err(Denial::CriticalMount));

    // A 10-level chain with no mounts still hits `MAX_DEPTH = 8` and fails closed.
    let mut chain = Vec::new();
    for i in 0..10_u32 {
        let mut node = block(&format!("/b/n{i}"), &format!("/dev/dm-{i}"));
        if i > 0 {
            node.crypto_backing = Some(format!("/b/n{}", i - 1));
        }
        chain.push(node);
    }
    let deep = Snapshot {
        drives: Vec::new(),
        blocks: chain.clone(),
    };
    assert!(tree_has_critical_mount(&deep, &chain[0]));
    assert!(tree_in_use(&deep, &chain[0]));
    assert_eq!(check_format(&deep, &chain[0]), Err(Denial::CriticalMount));
}

#[test]
fn a_member_of_a_pool_is_not_mounted_and_a_filesystem_is() {
    for kind in ["zfs_member", "LVM2_member", "linux_raid_member"] {
        let mut member = block("/b/p2", "/dev/nvme0n1p2");
        member.id_type = kind.into();
        assert_eq!(check_mount(&member), Err(Denial::PoolMember), "{kind}");
    }
    for kind in ["ext4", "btrfs", "vfat", ""] {
        let mut plain = block("/b/p2", "/dev/nvme0n1p2");
        plain.id_type = kind.into();
        assert_eq!(check_mount(&plain), Ok(()), "{kind}");
    }
}

#[test]
fn the_member_of_a_group_is_never_wiped_though_nothing_of_it_is_mounted() {
    let mut disk = block("/b/sda", "/dev/sda");
    disk.table_type = Some("gpt".into());
    disk.has_filesystem = false;
    for member in ["LVM2_member", "linux_raid_member", "zfs_member"] {
        // The physical volume of the root: what is mounted is a volume of its group.
        let mut pv = block("/b/sda3", "/dev/sda3");
        pv.id_type = member.into();
        pv.has_filesystem = false;
        pv.partition = Some(PartitionInfo {
            number: 3,
            offset: ALIGN,
            size: 50 * ALIGN,
            name: String::new(),
            part_uuid: String::new(),
            table_block: "/b/sda".into(),
            is_container: false,
        });
        let snap = Snapshot {
            drives: Vec::new(),
            blocks: vec![disk.clone(), pv.clone()],
        };
        assert_eq!(
            check_delete_partition(&snap, &pv),
            Err(Denial::InUse),
            "{member}"
        );
        assert_eq!(check_format(&snap, &pv), Err(Denial::InUse), "{member}");
        assert_eq!(
            check_resize(&snap, &pv, None),
            Err(Denial::InUse),
            "{member}"
        );
        assert_eq!(
            check_new_table(&snap, &disk),
            Err(Denial::InUse),
            "{member}"
        );
    }
    // A partition of a file system of its own is free to go once it is not mounted.
    let mut plain = block("/b/sdb1", "/dev/sdb1");
    plain.partition = Some(PartitionInfo {
        number: 1,
        offset: ALIGN,
        size: 50 * ALIGN,
        name: String::new(),
        part_uuid: String::new(),
        table_block: "/b/sdb".into(),
        is_container: false,
    });
    let free = Snapshot {
        drives: Vec::new(),
        blocks: vec![plain.clone()],
    };
    assert_eq!(check_delete_partition(&free, &plain), Ok(()));
}

#[test]
fn a_partition_with_only_its_swap_on_is_in_use() {
    let mut swap = block("/b/sdc2", "/dev/sdc2");
    swap.swap_active = true;
    swap.partition = Some(PartitionInfo {
        number: 2,
        offset: ALIGN,
        size: 50 * ALIGN,
        name: String::new(),
        part_uuid: String::new(),
        table_block: "/b/sdc".into(),
        is_container: false,
    });
    let snap = Snapshot {
        drives: Vec::new(),
        blocks: vec![swap.clone()],
    };
    assert_eq!(check_delete_partition(&snap, &swap), Err(Denial::InUse));
}
