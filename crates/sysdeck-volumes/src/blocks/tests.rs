use super::*;
use crate::props::tests::{path, props, var};

fn object(list: Vec<(&str, Vec<(&str, zbus::OwnedVariant)>)>) -> Interfaces {
    list.into_iter()
        .map(|(name, items)| (name.to_owned(), props(items)))
        .collect()
}

fn block_props(device: &str, size: u64) -> Vec<(&'static str, zbus::OwnedVariant)> {
    vec![
        ("Device", var(format!("{device}\0").into_bytes())),
        ("Size", var(size)),
        ("IdUsage", var("filesystem")),
        ("IdType", var("ext4")),
        ("IdLabel", var("data\u{7}")),
    ]
}

fn objects(items: Vec<(&str, Interfaces)>) -> Objects {
    items.into_iter().map(|(p, i)| (path(p), i)).collect()
}

const A: &str = "/org/freedesktop/UDisks2/block_devices/sda1";
const B: &str = "/org/freedesktop/UDisks2/block_devices/sda";

#[test]
fn a_block_device_says_what_it_is_and_what_uses_it() {
    let fs = vec![("MountPoints", var(vec![b"/mnt/data\0".to_vec()]))];
    let ifs = object(vec![
        (IF_BLOCK, block_props("/dev/sda1", 1 << 30)),
        (
            IF_PART,
            vec![("Table", var(path(B))), ("IsContainer", var(false))],
        ),
        (IF_FS, fs),
        (IF_SWAP, vec![("Active", var(true))]),
    ]);
    let blocks = Blocks::of(&objects(vec![(A, ifs)]));
    let block = &blocks.0[0];
    assert_eq!(block.device, "/dev/sda1");
    assert_eq!(
        (block.size, block.id_usage.as_str(), block.id_type.as_str()),
        (1 << 30, "filesystem", "ext4")
    );
    assert_eq!(block.label, "data ");
    assert_eq!(block.table_of.as_deref(), Some(B));
    assert_eq!(block.mounts, ["/mnt/data"]);
    assert!(block.swap_active && !block.has_table && !block.is_container);
}

#[test]
fn a_disk_with_a_table_an_array_member_and_an_opened_volume_are_told() {
    let disk = object(vec![
        (IF_BLOCK, block_props("/dev/sda", 1 << 40)),
        (IF_TABLE, vec![("Type", var("gpt"))]),
    ]);
    let locked = object(vec![
        (IF_BLOCK, {
            let mut p = block_props("/dev/sdb", 1 << 30);
            p.push((
                "MDRaidMember",
                var(path("/org/freedesktop/UDisks2/mdraid/r")),
            ));
            p
        }),
        (
            IF_ENC,
            vec![(
                "CleartextDevice",
                var(path("/org/freedesktop/UDisks2/block_devices/dm_0")),
            )],
        ),
    ]);
    let blocks = Blocks::of(&objects(vec![
        (B, disk),
        ("/org/freedesktop/UDisks2/block_devices/sdb", locked),
    ]));
    assert!(blocks.get(B).unwrap().has_table);
    let sdb = blocks
        .get("/org/freedesktop/UDisks2/block_devices/sdb")
        .unwrap();
    assert_eq!(
        sdb.md_member.as_deref(),
        Some("/org/freedesktop/UDisks2/mdraid/r")
    );
    assert_eq!(
        sdb.cleartext.as_deref(),
        Some("/org/freedesktop/UDisks2/block_devices/dm_0")
    );
}

#[test]
fn what_is_ignored_empty_or_out_of_place_is_left_out() {
    let mut hidden = block_props("/dev/sdc", 1 << 30);
    hidden.push(("HintIgnore", var(true)));
    let empty_loop = block_props("/dev/loop3", 0);
    let nameless = vec![("Size", var(1_u64 << 30))];
    let blocks = Blocks::of(&objects(vec![
        (
            "/org/freedesktop/UDisks2/block_devices/sdc",
            object(vec![(IF_BLOCK, hidden)]),
        ),
        (
            "/org/freedesktop/UDisks2/block_devices/loop3",
            object(vec![(IF_BLOCK, empty_loop)]),
        ),
        (
            "/org/freedesktop/UDisks2/block_devices/x",
            object(vec![(IF_BLOCK, nameless)]),
        ),
        (
            "/etc/passwd",
            object(vec![(IF_BLOCK, block_props("/dev/evil", 1))]),
        ),
        (
            "/org/freedesktop/UDisks2/drives/d",
            object(vec![(IF_BLOCK, block_props("/dev/drive", 1))]),
        ),
    ]));
    assert!(blocks.0.is_empty());
}

#[test]
fn the_face_of_an_array_is_found_by_the_array() {
    let array = "/org/freedesktop/UDisks2/mdraid/r";
    let mut face = block_props("/dev/md0", 1 << 30);
    face.push(("MDRaid", var(path(array))));
    let blocks = Blocks::of(&objects(vec![
        (
            "/org/freedesktop/UDisks2/block_devices/md0",
            object(vec![(IF_BLOCK, face)]),
        ),
        (
            A,
            object(vec![(IF_BLOCK, block_props("/dev/sda1", 1 << 30))]),
        ),
    ]));
    assert_eq!(blocks.face_of(array).unwrap().device, "/dev/md0");
    assert!(
        blocks
            .face_of("/org/freedesktop/UDisks2/mdraid/none")
            .is_none()
    );
}

#[test]
fn the_devices_are_sorted_and_bounded() {
    let many: Vec<_> = (0..MAX_BLOCKS + 20)
        .map(|n| {
            (
                format!("/org/freedesktop/UDisks2/block_devices/b{n:04}"),
                object(vec![(
                    IF_BLOCK,
                    block_props(&format!("/dev/b{n:04}"), 1 << 30),
                )]),
            )
        })
        .collect();
    let objects: Objects = many.into_iter().map(|(p, i)| (path(&p), i)).collect();
    let blocks = Blocks::of(&objects);
    assert_eq!(blocks.0.len(), MAX_BLOCKS);
    assert!(blocks.0.windows(2).all(|w| w[0].device <= w[1].device));
}

#[test]
fn a_physical_volume_says_its_group_and_what_is_free() {
    let vg = "/org/freedesktop/UDisks2/lvm2/data";
    let pv = vec![
        ("VolumeGroup", var(path(vg))),
        ("FreeSize", var(5_u64 << 20)),
    ];
    let ifs = object(vec![
        (IF_BLOCK, block_props("/dev/sda1", 1 << 30)),
        (IF_PV, pv),
    ]);
    let blocks = Blocks::of(&objects(vec![(A, ifs)]));
    assert_eq!(blocks.0[0].lvm_group.as_deref(), Some(vg));
    assert_eq!(blocks.0[0].pv_free, 5 << 20);
    let plain = Blocks::of(&objects(vec![(
        B,
        object(vec![(IF_BLOCK, block_props("/dev/sda", 1 << 30))]),
    )]));
    assert_eq!(
        (plain.0[0].lvm_group.clone(), plain.0[0].pv_free),
        (None, 0)
    );
}

#[test]
fn the_face_of_a_logical_volume_says_which_volume() {
    let lv = "/org/freedesktop/UDisks2/lvm2/data/root";
    let ifs = object(vec![
        (IF_BLOCK, block_props("/dev/dm-0", 1 << 30)),
        (IF_LV_BLOCK, vec![("LogicalVolume", var(path(lv)))]),
    ]);
    let blocks = Blocks::of(&objects(vec![(A, ifs)]));
    assert_eq!(blocks.0[0].lvm_volume.as_deref(), Some(lv));
}

#[test]
fn only_an_empty_loop_device_is_left_out() {
    let empty_loop = block_props("/dev/loop3", 0);
    let loop_with_size = block_props("/dev/loop4", 1 << 30);
    let empty_disk = block_props("/dev/sdz", 0);
    let blocks = Blocks::of(&objects(vec![
        (
            "/org/freedesktop/UDisks2/block_devices/loop3",
            object(vec![(IF_BLOCK, empty_loop)]),
        ),
        (
            "/org/freedesktop/UDisks2/block_devices/loop4",
            object(vec![(IF_BLOCK, loop_with_size)]),
        ),
        (
            "/org/freedesktop/UDisks2/block_devices/sdz",
            object(vec![(IF_BLOCK, empty_disk)]),
        ),
    ]));
    let devices: Vec<_> = blocks.0.iter().map(|b| b.device.as_str()).collect();
    assert_eq!(devices, ["/dev/loop4", "/dev/sdz"]);
}

#[test]
fn a_btrfs_filesystem_says_its_uuid() {
    let ifs = object(vec![
        (IF_BLOCK, {
            let mut p = block_props("/dev/sda1", 1 << 30);
            p.push(("IdUUID", var("1234-abcd")));
            p
        }),
        (IF_BTRFS, vec![("label", var("data"))]),
    ]);
    let plain = object(vec![(IF_BLOCK, block_props("/dev/sdb1", 1 << 30))]);
    let blocks = Blocks::of(&objects(vec![
        (A, ifs),
        ("/org/freedesktop/UDisks2/block_devices/sdb1", plain),
    ]));
    assert_eq!(
        (blocks.0[0].btrfs, blocks.0[0].uuid.as_str()),
        (true, "1234-abcd")
    );
    assert_eq!((blocks.0[1].btrfs, blocks.0[1].uuid.as_str()), (false, ""));
}
