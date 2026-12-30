use super::*;

fn block(name: &str, size: u64) -> Block {
    Block {
        path: format!("/org/freedesktop/UDisks2/block_devices/{name}"),
        device: format!("/dev/{name}"),
        size,
        ..Block::default()
    }
}

fn pin(name: &str) -> Pinned {
    let b = block(name, 1 << 30);
    Pinned {
        block: b.path,
        device: b.device,
        size: b.size,
    }
}

#[test]
fn a_free_disk_may_be_given_and_nothing_else_may() {
    let free = block("sda", 1 << 30);
    assert!(is_candidate(&Blocks(vec![free.clone()]), &free));
    let fails = |change: fn(&mut Block), why: &str| {
        let mut bad = block("sda", 1 << 30);
        change(&mut bad);
        let blocks = Blocks(vec![bad.clone()]);
        let Err(Trouble::Other(text)) = check_candidate(&blocks, &bad) else {
            panic!("{why} was to be refused");
        };
        assert!(!is_candidate(&blocks, &bad), "{why}");
        text
    };
    assert!(fails(|b| b.read_only = true, "read-only").contains("read-only"));
    assert!(fails(|b| b.size = 1 << 20, "small").contains("small"));
    assert!(fails(|b| b.has_table = true, "table").contains("partition table"));
    assert!(fails(|b| b.is_container = true, "container").contains("partition table"));
    assert!(fails(|b| b.md_member = Some("/x".into()), "member").contains("belongs"));
    assert!(fails(|b| b.md_raid = Some("/x".into()), "face").contains("belongs"));
    assert!(fails(|b| b.id_usage = "raid".into(), "raid usage").contains("belongs"));
    let zfs = |b: &mut Block| {
        b.id_usage = "filesystem".into();
        b.id_type = "zfs_member".into();
    };
    assert!(fails(zfs, "a disk of a pool").contains("belongs"));
    assert!(fails(|b| b.id_type = "LVM2_member".into(), "a pv").contains("belongs"));
    assert!(fails(|b| b.device = "/dev/md5".into(), "md").contains("another volume"));
    assert!(fails(|b| b.device = "/dev/dm-3".into(), "dm").contains("another volume"));
    assert!(
        fails(|b| b.device = "/dev/mapper/vg-root".into(), "mapper").contains("another volume")
    );
    let lv_of_luks = |b: &mut Block| {
        b.crypto_backing = Some("/x".into());
        b.lvm_volume = Some("/y".into());
    };
    assert!(fails(lv_of_luks, "a volume on a LUKS").contains("another volume"));
    assert!(fails(|b| b.lvm_volume = Some("/x".into()), "lv face").contains("another volume"));
    assert!(fails(|b| b.mounts = vec!["/mnt".into()], "mounted").contains("mounted"));
    assert!(fails(|b| b.mounts = vec!["/".into()], "root").contains("system stands"));
    assert!(fails(|b| b.swap_active = true, "swap").contains("swap"));
}

#[test]
fn a_device_with_a_filesystem_may_be_chosen_since_the_user_is_told() {
    let mut used = block("sda", 1 << 30);
    used.id_usage = "filesystem".into();
    used.id_type = "ext4".into();
    assert!(is_candidate(&Blocks(vec![used.clone()]), &used));
    let list = offered(&Blocks(vec![used]));
    assert_eq!(list[0].1, "/dev/sda (1.0 GiB, ext4: erased)");
}

#[test]
fn a_disk_of_the_smallest_size_is_taken_and_one_byte_less_is_not() {
    let exactly = block("sda", SMALLEST);
    assert!(is_candidate(&Blocks(vec![exactly.clone()]), &exactly));
    let less = block("sda", SMALLEST - 1);
    assert!(!is_candidate(&Blocks(vec![less.clone()]), &less));
}

#[test]
fn a_device_is_described_by_its_size_and_what_will_be_erased() {
    assert_eq!(describe("/dev/sdb", 1 << 30, ""), "/dev/sdb (1.0 GiB)");
    assert_eq!(
        describe("/dev/sdb", 1 << 30, "ext4"),
        "/dev/sdb (1.0 GiB, ext4: erased)"
    );
}

#[test]
fn only_free_devices_are_offered_in_order() {
    let mut busy = block("sdb", 1 << 30);
    busy.mounts = vec!["/mnt".into()];
    let blocks = Blocks(vec![block("sda", 1 << 30), busy, block("sdc", 1 << 30)]);
    let names: Vec<_> = offered(&blocks)
        .into_iter()
        .map(|(p, _)| p.device)
        .collect();
    assert_eq!(names, ["/dev/sda", "/dev/sdc"]);
}

#[test]
fn a_device_is_the_one_that_was_chosen_or_it_is_not() {
    let blocks = Blocks(vec![block("sda", 1 << 30)]);
    assert!(pinned(&blocks, &pin("sda")).is_ok());
    let msg = |p: &Pinned| match pinned(&blocks, p) {
        Err(Trouble::Other(text)) => text,
        other => panic!("{other:?}"),
    };
    assert!(msg(&pin("gone")).contains("not there"));
    let mut resized = pin("sda");
    resized.size = 5;
    assert!(msg(&resized).contains("not the one"));
    let mut renamed = pin("sda");
    renamed.device = "/dev/sdz".into();
    assert!(msg(&renamed).contains("not the one"));
}

#[test]
fn a_denial_says_why() {
    assert!(matches!(denial(Denial::Gone), Trouble::Other(t) if t.contains("not there")));
    assert!(matches!(denial(Denial::Critical), Trouble::Other(t) if t.contains("system")));
    assert!(matches!(denial(Denial::InUse), Trouble::Other(t) if t.contains("mounted")));
}

#[test]
fn an_unlocked_luks_volume_may_be_given_and_is_offered_as_such() {
    let mut cleartext = block("dm-0", 1 << 30);
    cleartext.device = "/dev/mapper/luks-1".into();
    cleartext.crypto_backing = Some("/org/freedesktop/UDisks2/block_devices/sda1".into());
    let blocks = Blocks(vec![cleartext.clone()]);
    assert!(is_candidate(&blocks, &cleartext));
    assert_eq!(
        offered(&blocks)[0].1,
        "/dev/mapper/luks-1 (1.0 GiB) · unlocked LUKS"
    );
    let mut mounted = cleartext;
    mounted.mounts = vec!["/mnt".into()];
    assert!(!is_candidate(&Blocks(vec![mounted.clone()]), &mounted));
}
