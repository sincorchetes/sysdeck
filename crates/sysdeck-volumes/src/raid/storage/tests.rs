use super::{guard::*, *};
use crate::candidates::Pinned;
use crate::{
    blocks::{Block, Blocks},
    raid::model::{Array, Member, Snapshot},
};

pub(crate) fn block(name: &str, size: u64) -> Block {
    Block {
        path: format!("/org/freedesktop/UDisks2/block_devices/{name}"),
        device: format!("/dev/{name}"),
        size,
        ..Block::default()
    }
}

pub(crate) fn pin(name: &str) -> Pinned {
    let b = block(name, 1 << 30);
    Pinned {
        block: b.path,
        device: b.device,
        size: b.size,
    }
}

pub(crate) fn member(name: &str, states: &[&str]) -> Member {
    Member {
        block: Some(block(name, 1 << 30).path),
        device: format!("/dev/{name}"),
        slot: 0,
        states: states.iter().map(|s| (*s).to_owned()).collect(),
        read_errors: 0,
    }
}

pub(crate) const ARRAY: &str = "/org/freedesktop/UDisks2/mdraid/r";

pub(crate) fn array(running: bool, members: Vec<Member>) -> Array {
    Array {
        path: ARRAY.into(),
        name: "data".into(),
        uuid: "u-1".into(),
        level: "raid1".into(),
        size: 1 << 30,
        running,
        degraded: 0,
        devices: 2,
        sync_action: "idle".into(),
        sync_permille: 0,
        face: running.then(|| block("md0", 1 << 30).path),
        device: "/dev/md0".into(),
        members,
    }
}

/// A snapshot with two free disks, an array and its face.
pub(crate) fn world(running: bool) -> Snapshot {
    let mut face = block("md0", 1 << 30);
    face.md_raid = Some(ARRAY.into());
    Snapshot {
        arrays: vec![array(
            running,
            vec![member("sdc", &["in_sync"]), member("sdd", &["spare"])],
        )],
        blocks: Blocks(vec![block("sda", 1 << 30), block("sdb", 1 << 30), face]),
    }
}

fn guard() -> ArrayGuard {
    ArrayGuard {
        uuid: "u-1".into(),
        level: "raid1".into(),
    }
}

fn refused(snapshot: &Snapshot, action: &Action) -> String {
    match verify(snapshot, action) {
        Err(Trouble::Other(text)) => text,
        other => panic!("it was to be refused: {other:?}"),
    }
}

#[test]
fn starting_needs_no_fresh_reading_and_the_rest_do() {
    assert!(!needs_fresh(&Action::Start {
        array: ARRAY.into()
    }));
    assert!(needs_fresh(&Action::Stop {
        array: ARRAY.into()
    }));
    assert!(needs_fresh(&Action::Delete {
        array: ARRAY.into(),
        guard: guard()
    }));
}

#[test]
fn an_array_that_is_not_there_is_not_touched() {
    let gone = Action::Stop {
        array: "/org/freedesktop/UDisks2/mdraid/other".into(),
    };
    assert!(refused(&world(true), &gone).contains("not there"));
    let start = Action::Start {
        array: "/org/freedesktop/UDisks2/mdraid/other".into(),
    };
    assert!(refused(&world(false), &start).contains("not there"));
    assert_eq!(
        verify(
            &world(false),
            &Action::Start {
                array: ARRAY.into()
            }
        ),
        Ok(())
    );
}

#[test]
fn an_array_in_use_is_not_stopped_or_deleted_and_one_that_is_idle_is() {
    let mut busy = world(true);
    busy.blocks.0[2].mounts = vec!["/mnt/data".into()];
    let stop = Action::Stop {
        array: ARRAY.into(),
    };
    assert!(refused(&busy, &stop).contains("mounted"));
    let delete = Action::Delete {
        array: ARRAY.into(),
        guard: guard(),
    };
    assert!(refused(&busy, &delete).contains("mounted"));
    busy.blocks.0[2].mounts = vec!["/".into()];
    assert!(refused(&busy, &stop).contains("system stands"));
    assert_eq!(verify(&world(true), &stop), Ok(()));
    assert_eq!(verify(&world(true), &delete), Ok(()));
    assert_eq!(
        verify(&world(false), &stop),
        Ok(()),
        "a stopped one has nothing to check"
    );
}

#[test]
fn an_array_that_is_not_the_one_shown_is_not_deleted() {
    for changed in [
        ArrayGuard {
            uuid: "other".into(),
            level: "raid1".into(),
        },
        ArrayGuard {
            uuid: "u-1".into(),
            level: "raid0".into(),
        },
    ] {
        let delete = Action::Delete {
            array: ARRAY.into(),
            guard: changed,
        };
        assert!(refused(&world(true), &delete).contains("not the one"));
    }
}

#[test]
fn a_sync_is_asked_of_a_running_array_only() {
    let check = Action::Sync {
        array: ARRAY.into(),
        action: SyncAction::Check,
    };
    assert_eq!(verify(&world(true), &check), Ok(()));
    assert!(refused(&world(false), &check).contains("not running"));
    assert_eq!(
        [SyncAction::Check, SyncAction::Repair, SyncAction::Idle].map(SyncAction::word),
        ["check", "repair", "idle"]
    );
}

#[test]
fn a_member_is_added_to_a_running_array_when_it_is_the_device_that_was_chosen() {
    let add = |name: &str| Action::AddMember {
        array: ARRAY.into(),
        member: pin(name),
    };
    assert_eq!(verify(&world(true), &add("sda")), Ok(()));
    assert!(refused(&world(false), &add("sda")).contains("not running"));
    assert!(refused(&world(true), &add("nothing")).contains("not there"));
    let mut grown = pin("sda");
    grown.size = 5;
    let changed = Action::AddMember {
        array: ARRAY.into(),
        member: grown,
    };
    assert!(refused(&world(true), &changed).contains("not the one"));
    let mut other = pin("sda");
    other.device = "/dev/sdz".into();
    let moved = Action::AddMember {
        array: ARRAY.into(),
        member: other,
    };
    assert!(refused(&world(true), &moved).contains("not the one"));
}

#[test]
fn only_a_spare_or_a_failed_device_is_taken_out() {
    let out = |name: &str| Action::RemoveMember {
        array: ARRAY.into(),
        block: block(name, 0).path,
    };
    assert_eq!(verify(&world(true), &out("sdd")), Ok(()), "a spare");
    assert!(refused(&world(true), &out("sdc")).contains("spare or a failed"));
    let mut failed = world(true);
    failed.arrays[0].members[0].states = vec!["faulty".into()];
    assert_eq!(verify(&failed, &out("sdc")), Ok(()));
    assert!(refused(&world(true), &out("sda")).contains("not a member"));
}

#[test]
fn a_new_array_needs_a_level_enough_devices_and_free_ones() {
    let create = |level: &str, chunk: u32, names: &[&str]| Action::Create {
        level: level.into(),
        name: "new".into(),
        chunk_kib: chunk,
        members: names.iter().map(|n| pin(n)).collect(),
    };
    let world = world(true);
    assert_eq!(verify(&world, &create("raid1", 0, &["sda", "sdb"])), Ok(()));
    assert!(refused(&world, &create("raid5", 0, &["sda", "sdb"])).contains("enough"));
    assert!(refused(&world, &create("raid9", 0, &["sda", "sdb"])).contains("level"));
    assert!(refused(&world, &create("raid1", 64, &["sda", "sdb"])).contains("chunk"));
    assert_eq!(
        verify(&world, &create("raid0", 64, &["sda", "sdb"])),
        Ok(())
    );
    assert!(refused(&world, &create("raid1", 0, &["sda", "sda"])).contains("twice"));
    assert!(refused(&world, &create("raid1", 0, &["sda", "nothing"])).contains("not there"));
    assert!(refused(&world, &create("raid1", 0, &["sda", "sdc"])).contains("not there"));
}

#[test]
fn the_levels_have_their_fewest_devices() {
    assert_eq!(fewest("raid1"), Some(2));
    assert_eq!(fewest("raid5"), Some(3));
    assert_eq!(fewest("raid6"), Some(4));
    assert_eq!(fewest("raid10"), Some(2));
    assert_eq!(fewest("nothing"), None);
}
