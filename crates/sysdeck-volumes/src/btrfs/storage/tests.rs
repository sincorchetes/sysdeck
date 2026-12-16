use super::{guard::*, *};
use crate::safety::CRITICAL_MOUNTS;
use crate::{
    blocks::{Block, Blocks},
    btrfs::model::{
        Snapshot,
        tests::{fs, member, sub},
    },
};

pub(crate) const SDA1: &str = "/org/freedesktop/UDisks2/block_devices/sda1";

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

pub(crate) fn guard() -> FsGuard {
    FsGuard {
        uuid: "uuid-a".into(),
    }
}

/// A mounted filesystem `a` of two devices with two subvolumes, and two free disks.
pub(crate) fn world(mount: &str) -> Snapshot {
    let data = fs(
        "a",
        vec![member("sda1", 100), member("sdb1", 100)],
        &[mount],
        vec![sub(256, "home"), sub(257, "snap")],
    );
    Snapshot {
        filesystems: vec![data],
        blocks: Blocks(vec![block("sdc"), block("sdd")]),
    }
}

fn refused(snapshot: &Snapshot, action: &Action) -> String {
    match verify(snapshot, action) {
        Err(Trouble::Other(text)) => text,
        other => panic!("it was to be refused: {other:?}"),
    }
}

fn pin_of(id: u64, path: &str) -> SubvolumePin {
    SubvolumePin {
        id,
        path: path.into(),
    }
}

#[test]
fn a_label_has_text_and_no_control_characters() {
    assert!(is_label("data") && is_label("my disk") && is_label(&"k".repeat(MAX_LABEL)));
    for bad in ["", "  ", "a\nb", "a\u{7}", &"k".repeat(MAX_LABEL + 1)] {
        assert!(!is_label(bad), "{bad:?}");
    }
}

#[test]
fn a_subvolume_is_somewhere_inside_the_filesystem_and_never_out_of_it() {
    for good in [
        "home",
        "a/b",
        "@",
        "@home",
        "snap.2026-12-16",
        "a_b+c",
        &"k".repeat(MAX_PATH),
    ] {
        assert!(is_subvolume_path(good), "{good}");
    }
    for bad in [
        "",
        "/",
        "/abs",
        "a/",
        "a//b",
        ".",
        "..",
        "../x",
        "a/../b",
        "a/./b",
        "a b",
        "n\u{e9}",
        "a\n",
        "a:b",
        &"k".repeat(MAX_PATH + 1),
    ] {
        assert!(!is_subvolume_path(bad), "{bad:?}");
    }
}

#[test]
fn every_change_is_checked_afresh() {
    assert!(needs_fresh(&Action::SetLabel {
        fs: SDA1.into(),
        guard: guard(),
        label: "x".into()
    }));
}

#[test]
fn a_filesystem_is_made_of_free_devices_at_levels_it_has_enough_of() {
    let make =
        |label: &str, data: &str, metadata: &str, devices: &[&str]| Action::CreateFilesystem {
            label: label.into(),
            data: data.into(),
            metadata: metadata.into(),
            members: devices.iter().map(|d| pin(d)).collect(),
        };
    let world = world("/mnt/a");
    assert_eq!(
        verify(&world, &make("new", "single", "dup", &["sdc"])),
        Ok(())
    );
    assert_eq!(
        verify(&world, &make("new", "raid1", "raid1", &["sdc", "sdd"])),
        Ok(())
    );
    assert!(refused(&world, &make("new", "raid1", "dup", &["sdc"])).contains("enough"));
    assert!(refused(&world, &make("new", "single", "raid1", &["sdc"])).contains("enough"));
    assert!(refused(&world, &make("new", "raid3", "dup", &["sdc"])).contains("level"));
    assert!(refused(&world, &make("new", "single", "raid9", &["sdc"])).contains("level"));
    assert!(refused(&world, &make("", "single", "dup", &["sdc"])).contains("label"));
    assert!(refused(&world, &make("new", "raid0", "dup", &["sdc", "sdc"])).contains("twice"));
    assert!(refused(&world, &make("new", "single", "dup", &["nothing"])).contains("not there"));
}

#[test]
fn a_device_is_added_to_a_filesystem_that_is_the_one_shown_and_mounted() {
    let add = |device: &str, guard: FsGuard| Action::AddDevice {
        fs: SDA1.into(),
        guard,
        member: pin(device),
    };
    assert_eq!(verify(&world("/mnt/a"), &add("sdc", guard())), Ok(()));
    assert_eq!(
        verify(&world("/"), &add("sdc", guard())),
        Ok(()),
        "adding is not taking away"
    );
    assert!(
        refused(
            &world("/mnt/a"),
            &add(
                "sdc",
                FsGuard {
                    uuid: "other".into()
                }
            )
        )
        .contains("not the one")
    );
    assert!(refused(&world("/mnt/a"), &add("nothing", guard())).contains("not there"));
    let mut unmounted = world("/mnt/a");
    unmounted.filesystems[0].mounts.clear();
    assert!(refused(&unmounted, &add("sdc", guard())).contains("not mounted"));
    let gone = Action::AddDevice {
        fs: "/x".into(),
        guard: guard(),
        member: pin("sdc"),
    };
    assert!(refused(&world("/mnt/a"), &gone).contains("not there"));
}

#[test]
fn only_a_device_of_a_filesystem_with_more_than_one_is_taken_out_and_never_from_the_system() {
    let out = |block: &str| Action::RemoveDevice {
        fs: SDA1.into(),
        guard: guard(),
        block: block.into(),
    };
    let sdb1 = "/org/freedesktop/UDisks2/block_devices/sdb1";
    assert_eq!(verify(&world("/mnt/a"), &out(sdb1)), Ok(()));
    assert!(
        refused(
            &world("/mnt/a"),
            &out("/org/freedesktop/UDisks2/block_devices/sdz")
        )
        .contains("not a device")
    );
    assert!(refused(&world("/"), &out(sdb1)).contains("system stands"));
    let mut single = world("/mnt/a");
    single.filesystems[0].members.truncate(1);
    assert!(refused(&single, &out(sdb1)).contains("only device"));
}

#[test]
fn a_subvolume_is_made_in_a_new_place_of_a_mounted_filesystem() {
    let make = |name: &str| Action::CreateSubvolume {
        fs: SDA1.into(),
        guard: guard(),
        name: name.into(),
    };
    assert_eq!(verify(&world("/mnt/a"), &make("data")), Ok(()));
    assert_eq!(
        verify(&world("/"), &make("data")),
        Ok(()),
        "making is not taking away"
    );
    assert!(refused(&world("/mnt/a"), &make("home")).contains("already"));
    assert!(refused(&world("/mnt/a"), &make("../x")).contains("place"));
    assert!(refused(&world("/mnt/a"), &make("/abs")).contains("place"));
}

#[test]
fn a_snapshot_is_of_the_subvolume_shown_to_a_new_place() {
    let snap = |source: SubvolumePin, dest: &str| Action::Snapshot {
        fs: SDA1.into(),
        guard: guard(),
        source,
        dest: dest.into(),
        read_only: true,
    };
    assert_eq!(
        verify(&world("/mnt/a"), &snap(pin_of(256, "home"), "home-old")),
        Ok(())
    );
    assert!(refused(&world("/mnt/a"), &snap(pin_of(999, "home"), "x")).contains("not the one"));
    assert!(
        refused(&world("/mnt/a"), &snap(pin_of(256, "elsewhere"), "x")).contains("not the one")
    );
    assert!(refused(&world("/mnt/a"), &snap(pin_of(256, "home"), "snap")).contains("already"));
    assert!(refused(&world("/mnt/a"), &snap(pin_of(256, "home"), "../x")).contains("place"));
}

#[test]
fn a_subvolume_is_removed_when_it_is_the_one_shown_and_the_system_does_not_stand_on_it() {
    let remove = |subvolume: SubvolumePin| Action::RemoveSubvolume {
        fs: SDA1.into(),
        guard: guard(),
        subvolume,
    };
    assert_eq!(
        verify(&world("/mnt/a"), &remove(pin_of(257, "snap"))),
        Ok(())
    );
    assert!(refused(&world("/mnt/a"), &remove(pin_of(258, "snap"))).contains("not the one"));
    assert!(refused(&world("/mnt/a"), &remove(pin_of(257, "other"))).contains("not the one"));
    for mount in CRITICAL_MOUNTS {
        assert!(
            refused(&world(mount), &remove(pin_of(257, "snap"))).contains("system stands"),
            "{mount}"
        );
    }
}

#[test]
fn a_label_is_set_on_the_filesystem_shown_only_while_it_is_not_mounted() {
    let set = |label: &str, uuid: &str| Action::SetLabel {
        fs: SDA1.into(),
        guard: FsGuard { uuid: uuid.into() },
        label: label.into(),
    };
    let mounted = refused(&world("/mnt/a"), &set("new", "uuid-a"));
    assert!(
        mounted.contains("unmount"),
        "found on a real UDisks2: {mounted}"
    );
    let mut unmounted = world("/mnt/a");
    unmounted.filesystems[0].mounts.clear();
    assert_eq!(verify(&unmounted, &set("new", "uuid-a")), Ok(()));
    assert!(refused(&unmounted, &set("new", "other")).contains("not the one"));
    assert!(refused(&unmounted, &set("", "uuid-a")).contains("label"));
    let gone = Action::SetLabel {
        fs: "/x".into(),
        guard: guard(),
        label: "n".into(),
    };
    assert!(refused(&world("/mnt/a"), &gone).contains("not the one"));
}

#[test]
fn the_levels_have_their_fewest_devices() {
    assert_eq!(fewest(&DATA_LEVELS, "single"), Some(1));
    assert_eq!(fewest(&DATA_LEVELS, "raid10"), Some(4));
    assert_eq!(fewest(&METADATA_LEVELS, "dup"), Some(1));
    assert_eq!(fewest(&METADATA_LEVELS, "raid6"), Some(3));
    assert_eq!(fewest(&DATA_LEVELS, "dup"), None);
}
