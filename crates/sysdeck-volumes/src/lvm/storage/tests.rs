use super::{guard::*, *};
use crate::{
    blocks::{Block, Blocks},
    lvm::model::{
        Snapshot,
        tests::{lv, pv, vg},
    },
};

pub(crate) const GROUP: &str = "/org/freedesktop/UDisks2/lvm2/a";
pub(crate) const ROOT: &str = "/org/freedesktop/UDisks2/lvm2/vg/root";

pub(crate) fn block(name: &str) -> Block {
    Block {
        path: format!("/org/freedesktop/UDisks2/block_devices/{name}"),
        device: format!("/dev/{name}"),
        size: 1 << 30,
        ..Block::default()
    }
}

pub(crate) fn pin(name: &str) -> Pinned {
    let b = block(name);
    Pinned {
        block: b.path,
        device: b.device,
        size: b.size,
    }
}

/// A group `a` of two devices (one of which keeps 30 bytes of the volume `root`), a
/// volume that is active and one that is not, and two free disks.
pub(crate) fn world() -> Snapshot {
    let root = lv("root", 30, true);
    let mut group = vg(
        "a",
        vec![root, lv("home", 20, false)],
        vec![pv("sda1", 100, 70), pv("sdb1", 100, 100)],
    );
    group.free = 170;
    let mut face = block("dm_root");
    face.lvm_volume = Some(ROOT.into());
    Snapshot {
        groups: vec![group],
        blocks: Blocks(vec![face, block("sdc"), block("sdd")]),
    }
}

fn refused(snapshot: &Snapshot, action: &Action) -> String {
    match verify(snapshot, action) {
        Err(Trouble::Other(text)) => text,
        other => panic!("it was to be refused: {other:?}"),
    }
}

fn guard() -> VolumeGuard {
    VolumeGuard {
        uuid: "lv-root".into(),
    }
}

fn root_face_mounted(mount: &str) -> Snapshot {
    let mut world = world();
    world.blocks.0[0].mounts = vec![mount.into()];
    world
}

#[test]
fn a_name_is_what_a_group_or_a_volume_can_be_called() {
    for good in [
        "data",
        "_x",
        "a.b",
        "a+b",
        "a-b",
        "9lives",
        &"k".repeat(MAX_NAME),
    ] {
        assert!(is_name(good), "{good}");
    }
    for bad in [
        "",
        "-a",
        ".",
        "..",
        ".hidden",
        "a b",
        "a/b",
        "n\u{e9}",
        "a\n",
        &"k".repeat(MAX_NAME + 1),
    ] {
        assert!(!is_name(bad), "{bad:?}");
    }
}

#[test]
fn every_change_is_checked_afresh() {
    assert!(needs_fresh(&Action::Activate {
        volume: ROOT.into()
    }));
}

#[test]
fn a_group_is_made_of_free_devices_with_a_name_that_is_new() {
    let make = |name: &str, devices: &[&str]| Action::CreateGroup {
        name: name.into(),
        members: devices.iter().map(|d| pin(d)).collect(),
    };
    assert_eq!(verify(&world(), &make("new", &["sdc", "sdd"])), Ok(()));
    assert!(refused(&world(), &make("a", &["sdc"])).contains("already"));
    assert!(refused(&world(), &make("bad name", &["sdc"])).contains("name"));
    assert!(refused(&world(), &make("new", &[])).contains("at least one"));
    assert!(refused(&world(), &make("new", &["sdc", "sdc"])).contains("twice"));
    assert!(refused(&world(), &make("new", &["nothing"])).contains("not there"));
}

#[test]
fn a_group_is_deleted_only_when_it_is_the_one_shown_and_nothing_of_it_is_in_use() {
    let delete = |uuid: &str| Action::DeleteGroup {
        group: GROUP.into(),
        guard: GroupGuard { uuid: uuid.into() },
    };
    assert_eq!(verify(&world(), &delete("vg-a")), Ok(()));
    assert!(refused(&world(), &delete("other")).contains("not the one"));
    assert!(refused(&root_face_mounted("/mnt/x"), &delete("vg-a")).contains("mounted"));
    assert!(refused(&root_face_mounted("/"), &delete("vg-a")).contains("system stands"));
    let gone = Action::DeleteGroup {
        group: "/org/freedesktop/UDisks2/lvm2/x".into(),
        guard: GroupGuard { uuid: "x".into() },
    };
    assert!(refused(&world(), &gone).contains("not there"));
}

#[test]
fn a_free_device_is_added_to_a_group_that_is_there() {
    let add = |group: &str, device: &str| Action::AddDevice {
        group: group.into(),
        member: pin(device),
    };
    assert_eq!(verify(&world(), &add(GROUP, "sdc")), Ok(()));
    assert!(
        refused(&world(), &add("/org/freedesktop/UDisks2/lvm2/x", "sdc")).contains("not there")
    );
    assert!(refused(&world(), &add(GROUP, "nothing")).contains("not there"));
}

#[test]
fn only_a_device_that_nothing_uses_is_taken_out() {
    let out = |device: &str| Action::RemoveDevice {
        group: GROUP.into(),
        block: block(device).path,
    };
    assert_eq!(verify(&world(), &out("sdb1")), Ok(()));
    assert!(refused(&world(), &out("sda1")).contains("move it off"));
    assert!(refused(&world(), &out("sdz")).contains("not a device"));
}

#[test]
fn what_a_device_keeps_is_moved_only_where_there_is_room() {
    let empty = |device: &str| Action::EmptyDevice {
        group: GROUP.into(),
        block: block(device).path,
    };
    assert_eq!(verify(&world(), &empty("sda1")), Ok(()));
    assert!(refused(&world(), &empty("sdb1")).contains("nothing to move"));
    let mut tight = world();
    tight.groups[0].devices[1].free = 10;
    assert!(refused(&tight, &empty("sda1")).contains("room"));
    assert!(refused(&world(), &empty("sdz")).contains("not a device"));
}

#[test]
fn a_volume_has_a_new_name_and_a_size_that_fits() {
    let create = |name: &str, size: u64| Action::CreateVolume {
        group: GROUP.into(),
        name: name.into(),
        size,
    };
    assert_eq!(verify(&world(), &create("data", 170)), Ok(()));
    assert!(refused(&world(), &create("data", 171)).contains("free space"));
    assert!(refused(&world(), &create("data", 0)).contains("zero"));
    assert!(refused(&world(), &create("root", 1)).contains("already"));
    assert!(refused(&world(), &create("-x", 1)).contains("name"));
}

#[test]
fn a_volume_is_deleted_when_it_is_the_one_shown_and_nothing_uses_it() {
    let delete = |uuid: &str| Action::DeleteVolume {
        volume: ROOT.into(),
        guard: VolumeGuard { uuid: uuid.into() },
    };
    assert_eq!(verify(&world(), &delete("lv-root")), Ok(()));
    assert!(refused(&world(), &delete("other")).contains("not the one"));
    assert!(refused(&root_face_mounted("/home"), &delete("lv-root")).contains("mounted"));
    assert!(refused(&root_face_mounted("/usr"), &delete("lv-root")).contains("system stands"));
    let mut pool = world();
    pool.groups[0].volumes[0].kind = "pool".into();
    assert!(refused(&pool, &delete("lv-root")).contains("plain"));
}

#[test]
fn a_volume_is_only_made_bigger_and_by_what_the_group_has_free() {
    let grow = |size: u64, filesystem: Option<&str>| Action::GrowVolume {
        volume: ROOT.into(),
        new_size: size,
        filesystem: filesystem.map(|f| block(f).path),
        guard: guard(),
    };
    assert_eq!(verify(&world(), &grow(40, None)), Ok(()));
    assert_eq!(verify(&world(), &grow(200, None)), Ok(()), "30 + 170 free");
    assert!(refused(&world(), &grow(201, None)).contains("free space"));
    assert!(refused(&world(), &grow(30, None)).contains("bigger"));
    assert!(refused(&world(), &grow(10, None)).contains("smaller"));
    assert_eq!(verify(&world(), &grow(40, Some("dm_root"))), Ok(()));
    assert!(refused(&world(), &grow(40, Some("other"))).contains("not the same"));
    let other = Action::GrowVolume {
        volume: ROOT.into(),
        new_size: 40,
        filesystem: None,
        guard: VolumeGuard { uuid: "x".into() },
    };
    assert!(refused(&world(), &other).contains("not the one"));
}

#[test]
fn a_volume_is_activated_when_it_is_not_and_deactivated_when_nothing_uses_it() {
    let home = "/org/freedesktop/UDisks2/lvm2/vg/home";
    assert_eq!(
        verify(
            &world(),
            &Action::Activate {
                volume: home.into()
            }
        ),
        Ok(())
    );
    assert!(
        refused(
            &world(),
            &Action::Activate {
                volume: ROOT.into()
            }
        )
        .contains("already active")
    );
    assert_eq!(
        verify(
            &world(),
            &Action::Deactivate {
                volume: ROOT.into()
            }
        ),
        Ok(())
    );
    assert!(
        refused(
            &world(),
            &Action::Deactivate {
                volume: home.into()
            }
        )
        .contains("not active")
    );
    assert!(
        refused(
            &root_face_mounted("/mnt/x"),
            &Action::Deactivate {
                volume: ROOT.into()
            }
        )
        .contains("mounted")
    );
    assert!(
        refused(
            &root_face_mounted("/"),
            &Action::Deactivate {
                volume: ROOT.into()
            }
        )
        .contains("system stands")
    );
}

#[test]
fn a_snapshot_has_a_new_name_and_room_in_the_group() {
    let snap = |name: &str, size: u64| Action::Snapshot {
        volume: ROOT.into(),
        name: name.into(),
        size,
    };
    assert_eq!(verify(&world(), &snap("before", 10)), Ok(()));
    assert!(refused(&world(), &snap("home", 10)).contains("already"));
    assert!(refused(&world(), &snap("before", 171)).contains("free space"));
    assert!(refused(&world(), &snap("before", 0)).contains("zero"));
}
