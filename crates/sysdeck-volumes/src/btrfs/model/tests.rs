use super::*;

pub(crate) fn sub(id: u64, path: &str) -> Subvolume {
    Subvolume {
        id,
        parent: 5,
        path: path.into(),
    }
}

pub(crate) fn member(name: &str, size: u64) -> Member {
    Member {
        block: format!("/org/freedesktop/UDisks2/block_devices/{name}"),
        device: format!("/dev/{name}"),
        size,
    }
}

pub(crate) fn fs(name: &str, members: Vec<Member>, mounts: &[&str], subs: Vec<Subvolume>) -> Fs {
    Fs {
        block: members[0].block.clone(),
        device: members[0].device.clone(),
        label: name.into(),
        uuid: format!("uuid-{name}"),
        members,
        used: 10,
        mounts: mounts.iter().map(|m| (*m).to_owned()).collect(),
        subvolumes: subs,
    }
}

fn two() -> Snapshot {
    Snapshot {
        filesystems: vec![
            fs(
                "a",
                vec![member("sda1", 100), member("sdb1", 100)],
                &["/mnt/a"],
                vec![sub(256, "home"), sub(257, "snap")],
            ),
            fs("b", vec![member("sdc1", 50)], &[], vec![]),
        ],
        blocks: Blocks::default(),
    }
}

#[test]
fn a_filesystem_is_as_big_as_its_devices_and_is_mounted_when_it_has_a_mount() {
    let snapshot = two();
    assert_eq!(snapshot.filesystems[0].size(), 200);
    assert!(snapshot.filesystems[0].is_mounted() && !snapshot.filesystems[1].is_mounted());
}

#[test]
fn the_rows_are_each_filesystem_then_its_subvolumes() {
    assert_eq!(
        two().rows(),
        [
            Row::Fs(0),
            Row::Subvolume(0, 0),
            Row::Subvolume(0, 1),
            Row::Fs(1)
        ]
    );
    assert!(Snapshot::default().rows().is_empty());
}

#[test]
fn a_row_is_found_again_by_its_key_and_two_subvolumes_never_share_one() {
    let snapshot = two();
    let sda1 = "/org/freedesktop/UDisks2/block_devices/sda1";
    assert_eq!(snapshot.key(Row::Fs(0)).as_deref(), Some(sda1));
    assert_eq!(
        snapshot.key(Row::Subvolume(0, 1)),
        Some(format!("{sda1}#257"))
    );
    assert_ne!(
        snapshot.key(Row::Subvolume(0, 0)),
        snapshot.key(Row::Subvolume(0, 1))
    );
    assert_eq!(snapshot.key(Row::Fs(9)), None);
    assert_eq!(snapshot.key(Row::Subvolume(0, 9)), None);
    assert_eq!(snapshot.key(Row::Subvolume(9, 0)), None);
}

#[test]
fn a_filesystem_is_found_by_its_block() {
    let snapshot = two();
    assert_eq!(
        snapshot
            .fs("/org/freedesktop/UDisks2/block_devices/sdc1")
            .unwrap()
            .label,
        "b"
    );
    assert!(snapshot.fs("/x").is_none());
}
