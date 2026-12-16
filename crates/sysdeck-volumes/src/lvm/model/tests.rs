use super::*;

pub(crate) fn lv(name: &str, size: u64, active: bool) -> Lv {
    Lv {
        path: format!("/org/freedesktop/UDisks2/lvm2/vg/{name}"),
        name: name.into(),
        uuid: format!("lv-{name}"),
        size,
        active,
        kind: "block".into(),
        face: active.then(|| format!("/org/freedesktop/UDisks2/block_devices/dm_{name}")),
        device: format!("/dev/vg/{name}"),
    }
}

pub(crate) fn pv(name: &str, size: u64, free: u64) -> Pv {
    Pv {
        block: format!("/org/freedesktop/UDisks2/block_devices/{name}"),
        device: format!("/dev/{name}"),
        size,
        free,
    }
}

pub(crate) fn vg(name: &str, volumes: Vec<Lv>, devices: Vec<Pv>) -> Vg {
    let size = devices.iter().map(|d| d.size).sum();
    let free = devices.iter().map(|d| d.free).sum();
    Vg {
        path: format!("/org/freedesktop/UDisks2/lvm2/{name}"),
        name: name.into(),
        uuid: format!("vg-{name}"),
        size,
        free,
        missing: 0,
        devices,
        volumes,
    }
}

fn two_groups() -> Snapshot {
    Snapshot {
        groups: vec![
            vg(
                "a",
                vec![lv("root", 10, true), lv("home", 20, false)],
                vec![pv("sda1", 100, 70)],
            ),
            vg("b", vec![], vec![pv("sdb1", 50, 50), pv("sdc1", 50, 20)]),
        ],
        blocks: Blocks::default(),
    }
}

#[test]
fn a_physical_volume_knows_what_is_used() {
    assert_eq!(pv("x", 100, 70).used(), 30);
    assert_eq!(pv("x", 100, 100).used(), 0);
    assert_eq!(pv("x", 100, 500).used(), 0, "never below nothing");
}

#[test]
fn only_a_plain_volume_is_plain() {
    assert!(lv("a", 1, true).is_plain());
    let mut pool = lv("p", 1, true);
    pool.kind = "pool".into();
    assert!(!pool.is_plain());
}

#[test]
fn the_rows_are_each_group_then_its_volumes_then_its_devices() {
    let rows = two_groups().rows();
    assert_eq!(
        rows,
        [
            Row::Group(0),
            Row::Volume(0, 0),
            Row::Volume(0, 1),
            Row::Device(0, 0),
            Row::Group(1),
            Row::Device(1, 0),
            Row::Device(1, 1),
        ]
    );
    assert!(Snapshot::default().rows().is_empty());
}

#[test]
fn a_row_is_found_again_by_its_key() {
    let snapshot = two_groups();
    assert_eq!(
        snapshot.key(Row::Group(1)).as_deref(),
        Some("/org/freedesktop/UDisks2/lvm2/b")
    );
    assert_eq!(
        snapshot.key(Row::Volume(0, 1)).as_deref(),
        Some("/org/freedesktop/UDisks2/lvm2/vg/home")
    );
    assert_eq!(
        snapshot.key(Row::Device(1, 1)).as_deref(),
        Some("/org/freedesktop/UDisks2/block_devices/sdc1")
    );
    assert_eq!(snapshot.key(Row::Group(9)), None);
    assert_eq!(snapshot.key(Row::Volume(0, 9)), None);
    assert_eq!(snapshot.key(Row::Device(9, 0)), None);
}

#[test]
fn groups_and_volumes_are_found_by_path() {
    let snapshot = two_groups();
    assert_eq!(
        snapshot
            .group("/org/freedesktop/UDisks2/lvm2/b")
            .unwrap()
            .name,
        "b"
    );
    assert!(snapshot.group("/x").is_none());
    let (group, volume) = snapshot
        .volume("/org/freedesktop/UDisks2/lvm2/vg/home")
        .unwrap();
    assert_eq!((group.name.as_str(), volume.name.as_str()), ("a", "home"));
    assert!(snapshot.volume("/x").is_none());
}
