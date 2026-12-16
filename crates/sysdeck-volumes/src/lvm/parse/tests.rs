use std::collections::HashMap;

use zbus::OwnedVariant;

use super::*;
use crate::props::tests::{path, props, var};

const VG: &str = "/org/freedesktop/UDisks2/lvm2/data";
const ROOT_LV: &str = "/org/freedesktop/UDisks2/lvm2/data/root";
const POOL_LV: &str = "/org/freedesktop/UDisks2/lvm2/data/pool";
const SDA1: &str = "/org/freedesktop/UDisks2/block_devices/sda1";
const FACE: &str = "/org/freedesktop/UDisks2/block_devices/dm_0";

fn block(device: &str, extra: Vec<(&'static str, OwnedVariant)>, pv: bool) -> Interfaces {
    let mut items = vec![
        ("Device", var(format!("{device}\0").into_bytes())),
        ("Size", var(1_u64 << 30)),
    ];
    items.extend(extra);
    let mut ifs = HashMap::from([("org.freedesktop.UDisks2.Block".to_owned(), props(items))]);
    if pv {
        ifs.insert(
            "org.freedesktop.UDisks2.PhysicalVolume".to_owned(),
            props(vec![
                ("VolumeGroup", var(path(VG))),
                ("FreeSize", var(1_u64 << 29)),
            ]),
        );
    }
    ifs
}

fn group(extra: Vec<(&'static str, OwnedVariant)>) -> Interfaces {
    let mut items = vec![
        ("Name", var("data")),
        ("UUID", var("vg-1")),
        ("Size", var(1_u64 << 30)),
        ("FreeSize", var(1_u64 << 29)),
        ("MissingPhysicalVolumes", var(vec!["uuid-gone".to_owned()])),
    ];
    items.extend(extra);
    HashMap::from([(IF_GROUP.to_owned(), props(items))])
}

fn volume(name: &str, kind: &str, active: bool, face: Option<&str>) -> Interfaces {
    let mut items = vec![
        ("VolumeGroup", var(path(VG))),
        ("Name", var(name.to_owned())),
        ("UUID", var(format!("lv-{name}"))),
        ("Size", var(1_u64 << 28)),
        ("Type", var(kind.to_owned())),
        ("Active", var(active)),
    ];
    if let Some(face) = face {
        items.push(("BlockDevice", var(path(face))));
    }
    HashMap::from([(IF_VOLUME.to_owned(), props(items))])
}

fn objects() -> Objects {
    [
        (VG, group(vec![])),
        (ROOT_LV, volume("root", "block", true, Some(FACE))),
        (POOL_LV, volume("pool", "pool", false, None)),
        (SDA1, block("/dev/sda1", vec![], true)),
        (FACE, block("/dev/dm-0", vec![], false)),
    ]
    .into_iter()
    .map(|(p, i)| (path(p), i))
    .collect()
}

#[test]
fn a_group_says_what_it_is_its_devices_and_its_volumes() {
    let snapshot = snapshot(&objects());
    let [group] = &snapshot.groups[..] else {
        panic!("one group");
    };
    assert_eq!((group.name.as_str(), group.uuid.as_str()), ("data", "vg-1"));
    assert_eq!(
        (group.size, group.free, group.missing),
        (1 << 30, 1 << 29, 1)
    );
    assert_eq!(group.devices.len(), 1);
    assert_eq!(
        (group.devices[0].device.as_str(), group.devices[0].free),
        ("/dev/sda1", 1 << 29)
    );
    let names: Vec<_> = group
        .volumes
        .iter()
        .map(|v| (v.name.as_str(), v.kind.as_str(), v.active))
        .collect();
    assert_eq!(names, [("pool", "pool", false), ("root", "block", true)]);
    let root = &group.volumes[1];
    assert_eq!(
        (root.face.as_deref(), root.device.as_str()),
        (Some(FACE), "/dev/dm-0")
    );
    assert!(group.volumes[0].face.is_none());
    assert_eq!(snapshot.volume(ROOT_LV).unwrap().1.name, "root");
}

#[test]
fn a_face_that_is_not_a_block_device_of_udisks_is_ignored() {
    let mut objects = objects();
    objects.insert(
        path("/org/freedesktop/UDisks2/lvm2/other/x"),
        volume("x", "block", true, Some("/etc/passwd")),
    );
    let snapshot = snapshot(&objects);
    assert_eq!(snapshot.groups.len(), 1);
    let odd = snapshot.groups[0]
        .volumes
        .iter()
        .find(|v| v.name == "x")
        .unwrap();
    assert_eq!((odd.face.clone(), odd.device.as_str()), (None, ""));
}

#[test]
fn what_is_out_of_place_is_left_out() {
    let mut objects = objects();
    objects.insert(
        path("/org/freedesktop/UDisks2/block_devices/vg"),
        group(vec![]),
    );
    objects.insert(
        path("/org/freedesktop/UDisks2/lvm2/data/too/deep"),
        group(vec![]),
    );
    let snapshot = snapshot(&objects);
    assert_eq!(snapshot.groups.len(), 1);
}

#[test]
fn the_groups_are_sorted_by_name_and_bounded() {
    let many: Objects = (0..MAX_GROUPS + 5)
        .map(|n| {
            (
                path(&format!("/org/freedesktop/UDisks2/lvm2/g{n:03}")),
                group(vec![("Name", var(format!("n{:03}", MAX_GROUPS + 5 - n)))]),
            )
        })
        .collect();
    let snapshot = snapshot(&many);
    assert_eq!(snapshot.groups.len(), MAX_GROUPS);
    assert!(snapshot.groups.windows(2).all(|w| w[0].name <= w[1].name));
}

#[test]
fn the_volumes_and_devices_of_a_group_are_bounded() {
    let mut objects = objects();
    for n in 0..MAX_ITEMS + 9 {
        objects.insert(
            path(&format!("/org/freedesktop/UDisks2/lvm2/data/v{n:03}")),
            volume(&format!("v{n:03}"), "block", false, None),
        );
        objects.insert(
            path(&format!("/org/freedesktop/UDisks2/block_devices/pv{n:03}")),
            block(&format!("/dev/pv{n:03}"), vec![], true),
        );
    }
    let group = &snapshot(&objects).groups[0];
    assert_eq!(
        (group.volumes.len(), group.devices.len()),
        (MAX_ITEMS, MAX_ITEMS)
    );
}

#[test]
fn only_the_paths_of_groups_and_volumes_are_sent_back() {
    assert!(is_group_path(VG) && !is_volume_path(VG));
    assert!(is_volume_path(ROOT_LV) && !is_group_path(ROOT_LV));
    for bad in [
        "",
        "/",
        PREFIX,
        "/org/freedesktop/UDisks2/lvm2/",
        "/org/freedesktop/UDisks2/lvm2/a/b/c",
        "/org/freedesktop/UDisks2/lvm2/a//b",
        "/org/freedesktop/UDisks2/lvm2/a/",
        "/org/freedesktop/UDisks2/lvm2/../x",
        "/org/freedesktop/UDisks2/lvm2/a b",
        SDA1,
        "/etc/passwd",
    ] {
        assert!(!is_group_path(bad) && !is_volume_path(bad), "{bad}");
    }
}
