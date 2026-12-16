use std::collections::HashMap;

use zbus::OwnedVariant;

use super::*;
use crate::props::tests::{path, props, var};

const SDA1: &str = "/org/freedesktop/UDisks2/block_devices/sda1";
const SDB1: &str = "/org/freedesktop/UDisks2/block_devices/sdb1";
const SDC1: &str = "/org/freedesktop/UDisks2/block_devices/sdc1";

fn block(device: &str, uuid: &str, mount: Option<&str>, btrfs: bool) -> Interfaces {
    let items: Vec<(&str, OwnedVariant)> = vec![
        ("Device", var(format!("{device}\0").into_bytes())),
        ("Size", var(100_u64 << 20)),
        ("IdUUID", var(uuid.to_owned())),
        ("IdType", var("btrfs")),
    ];
    let mut ifs = HashMap::from([("org.freedesktop.UDisks2.Block".to_owned(), props(items))]);
    if let Some(mount) = mount {
        ifs.insert(
            "org.freedesktop.UDisks2.Filesystem".to_owned(),
            props(vec![(
                "MountPoints",
                var(vec![format!("{mount}\0").into_bytes()]),
            )]),
        );
    }
    if btrfs {
        ifs.insert(
            IF_BTRFS.to_owned(),
            props(vec![
                ("label", var("data\u{7}")),
                ("used", var(5_u64 << 20)),
                ("num_devices", var(2_u64)),
            ]),
        );
    }
    ifs
}

fn objects() -> Objects {
    [
        (SDA1, block("/dev/sda1", "u-1", Some("/mnt/data"), true)),
        (SDB1, block("/dev/sdb1", "u-1", None, true)),
        (SDC1, block("/dev/sdc1", "u-2", None, true)),
    ]
    .into_iter()
    .map(|(p, i)| (path(p), i))
    .collect()
}

#[test]
fn a_filesystem_shared_by_two_devices_is_one_with_both_as_members() {
    let snapshot = snapshot(&objects(), &HashMap::new());
    assert_eq!(snapshot.filesystems.len(), 2);
    let data = snapshot
        .filesystems
        .iter()
        .find(|f| f.uuid == "u-1")
        .unwrap();
    assert_eq!((data.label.as_str(), data.used), ("data ", 5 << 20));
    let members: Vec<_> = data.members.iter().map(|m| m.device.as_str()).collect();
    assert_eq!(members, ["/dev/sda1", "/dev/sdb1"]);
    assert_eq!(
        (data.block.as_str(), data.mounts.clone()),
        (SDA1, vec!["/mnt/data".to_owned()])
    );
    assert_eq!(data.size(), 200 << 20);
}

#[test]
fn the_mounted_ones_are_the_ones_whose_subvolumes_are_asked_for() {
    assert_eq!(mounted(&objects()), [SDA1]);
}

#[test]
fn the_subvolumes_of_a_filesystem_come_with_it() {
    let subs = HashMap::from([(
        SDA1.to_owned(),
        subvolumes(vec![(257, 5, "snap".into()), (256, 5, "home".into())]),
    )]);
    let snapshot = snapshot(&objects(), &subs);
    let data = snapshot.fs(SDA1).unwrap();
    let paths: Vec<_> = data.subvolumes.iter().map(|s| s.path.as_str()).collect();
    assert_eq!(paths, ["home", "snap"]);
    assert!(snapshot.fs(SDC1).unwrap().subvolumes.is_empty());
}

#[test]
fn what_the_system_says_of_a_subvolume_is_cleaned_and_bounded() {
    let many: Vec<_> = (0..MAX_SUBVOLUMES as u64 + 9)
        .map(|n| (n, 5, format!("s{n:04}")))
        .collect();
    assert_eq!(subvolumes(many).len(), MAX_SUBVOLUMES);
    let odd = subvolumes(vec![(300, 5, "a\u{1b}[2Jb".into())]);
    assert_eq!(odd[0].path, "a [2Jb");
    assert!(subvolumes(vec![]).is_empty());
}

#[test]
fn a_block_without_the_interface_of_btrfs_is_not_a_filesystem_we_manage() {
    let mut objects = objects();
    objects.insert(path(SDC1), block("/dev/sdc1", "u-2", None, false));
    let snapshot = snapshot(&objects, &HashMap::new());
    assert_eq!(snapshot.filesystems.len(), 1);
}

#[test]
fn the_filesystems_are_sorted_and_bounded() {
    let many: Objects = (0..MAX_FILESYSTEMS + 4)
        .map(|n| {
            let name = format!("/org/freedesktop/UDisks2/block_devices/d{n:03}");
            (
                path(&name),
                block(&format!("/dev/d{n:03}"), &format!("u{n}"), None, true),
            )
        })
        .collect();
    let snapshot = snapshot(&many, &HashMap::new());
    assert_eq!(snapshot.filesystems.len(), MAX_FILESYSTEMS);
    assert!(
        snapshot
            .filesystems
            .windows(2)
            .all(|w| (&w[0].label, &w[0].device) <= (&w[1].label, &w[1].device))
    );
}

#[test]
fn the_devices_of_a_filesystem_are_bounded() {
    let crowd: Objects = (0..MAX_DEVICES + 5)
        .map(|n| {
            let name = format!("/org/freedesktop/UDisks2/block_devices/m{n:03}");
            (
                path(&name),
                block(&format!("/dev/m{n:03}"), "same", None, true),
            )
        })
        .collect();
    let snapshot = snapshot(&crowd, &HashMap::new());
    assert_eq!(snapshot.filesystems.len(), 1);
    assert_eq!(snapshot.filesystems[0].members.len(), MAX_DEVICES);
}
