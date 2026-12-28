//! The sweep that is asked for on the socket of the runs: the three layers in one line of counts,
//! and the program that answers it on the connection.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::io::{Read, Write};
use std::os::fd::OwnedFd;
use std::os::unix::net::{UnixListener, UnixStream};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

use common::*;
use sysdeck_backup_btrfs::{FakeBtrfs, Inspection as Subvolume, SnapRef as BtrfsSnap, SubvolUuid};
use sysdeck_backup_cycle::{Paths, swept};
use sysdeck_backup_snap::{FsUuid, RunId, SnapshotName, SubvolumePath, ZfsName};
use sysdeck_backup_wire::{Class, serve_btrfs, serve_zfs};
use sysdeck_backup_zfs::{CanMount, FakeZfs, SnapRef as ZfsSnap, Snapshot};

const BIN: &str = env!("CARGO_BIN_EXE_sysdeck-backup-cycle");
const FS: &str = "d850e6f5-459f-44da-b3be-9a0168fd2c10";
const HOME: &str = "1aa71392-2c05-d64a-a03f-37245336b958";
const LVM_ONLY: &str = "removed=0 unmounted=0 kept=0 failed=0 lookalikes=0 journals=0";

fn orphan() -> SnapshotName {
    SnapshotName::new(NOW, RunId::new(0xab)).unwrap()
}

fn zfs_classes(paths: &Paths, zfs: &Arc<Mutex<FakeZfs>>) {
    for (path, class) in [
        (&paths.zfs_snapshot_socket, Class::ZfsSnapshot),
        (&paths.zfs_mount_socket, Class::ZfsMount),
    ] {
        let listener = UnixListener::bind(path).unwrap();
        let zfs = Arc::clone(zfs);
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let _ = serve_zfs(class, &stream, &stream, &mut *zfs.lock().unwrap());
            }
        });
    }
}

fn btrfs_classes(paths: &Paths, btrfs: &Arc<Mutex<FakeBtrfs>>) {
    for (path, class) in [
        (&paths.btrfs_snapshot_socket, Class::BtrfsSnapshot),
        (&paths.btrfs_mount_socket, Class::BtrfsMount),
    ] {
        let listener = UnixListener::bind(path).unwrap();
        let btrfs = Arc::clone(btrfs);
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let _ = serve_btrfs(class, &stream, &stream, &mut *btrfs.lock().unwrap());
            }
        });
    }
}

#[test]
fn the_volumes_alone_say_their_counts_and_without_their_classes_there_is_no_sweep() {
    let world = World::new("vg0/data\n");
    world.fake.lock().unwrap().seed(SNAP, true, None);
    assert_eq!(
        swept(&world.paths).unwrap(),
        "removed=1 unmounted=0 kept=0 failed=0 lookalikes=0 journals=0"
    );
    assert_eq!(swept(&world.paths).unwrap(), LVM_ONLY);
    assert_eq!(swept(&World::silent("vg0/data\n").paths), None);
}

#[test]
fn a_dataset_in_the_list_adds_the_counts_of_zfs() {
    let world = World::new("vg0/data\nzfs:tank/home\n");
    // The classes of ZFS are not there: the dataset cannot be read, and the counts say so.
    assert_eq!(
        swept(&world.paths).unwrap(),
        format!("{LVM_ONLY} zfs removed=0 kept=0 unread=1")
    );
    let dataset = ZfsName::new("tank/home").unwrap();
    let seen = sysdeck_backup_zfs::Inspection {
        filesystem: true,
        guid: 7,
        available: 10 << 30,
        canmount: CanMount::On,
        encrypted: false,
        key_loaded: false,
    };
    let zfs = Arc::new(Mutex::new(FakeZfs::new().with_dataset(&dataset, seen)));
    let left = ZfsSnap {
        snapshot: Snapshot::new(dataset, orphan()),
        guid: 9,
    };
    zfs.lock().unwrap().plant(&left, true, None);
    zfs_classes(&world.paths, &zfs);
    assert_eq!(
        swept(&world.paths).unwrap(),
        format!("{LVM_ONLY} zfs removed=1 kept=0 unread=0")
    );
    assert!(zfs.lock().unwrap().snapshots().is_empty());
    std::fs::write(&world.paths.volumes, "zfs:tank/../x\n").unwrap();
    assert_eq!(swept(&world.paths), None, "a list that cannot be read");
}

#[test]
fn a_subvolume_in_the_list_adds_the_counts_of_btrfs_after_those_of_zfs() {
    let world = World::new(&format!("vg0/data\nbtrfs:{FS}/@home\n"));
    assert_eq!(
        swept(&world.paths).unwrap(),
        format!("{LVM_ONLY} btrfs removed=0 unmounted=0 kept=0 unread=1")
    );
    let (fs, home) = (
        FsUuid::new(FS).unwrap(),
        SubvolumePath::new("@home").unwrap(),
    );
    let seen = Subvolume {
        id: 256,
        uuid: SubvolUuid::new(HOME).unwrap(),
        writable: true,
        missing: 0,
        free: 1 << 40,
        unallocated: 1 << 39,
        metadata_free: 1 << 30,
        nested: 0,
        mounted_inside: 0,
    };
    let btrfs = Arc::new(Mutex::new(
        FakeBtrfs::new().with_subvolume(&fs, &home, seen),
    ));
    let left = BtrfsSnap {
        fs,
        name: orphan(),
        id: 300,
        uuid: SubvolUuid::new("01f21dd2-2be3-bf40-afdf-93d0f5391a09").unwrap(),
        parent: SubvolUuid::new(HOME).unwrap(),
    };
    btrfs.lock().unwrap().plant(&left, None, None);
    btrfs_classes(&world.paths, &btrfs);
    assert_eq!(
        swept(&world.paths).unwrap(),
        format!("{LVM_ONLY} btrfs removed=1 unmounted=0 kept=0 unread=0")
    );
    assert!(btrfs.lock().unwrap().snapshots().is_empty());
    std::fs::write(
        &world.paths.volumes,
        format!("vg0/data\nzfs:tank/home\nbtrfs:{FS}/@home\n"),
    )
    .unwrap();
    assert_eq!(
        swept(&world.paths).unwrap(),
        format!(
            "{LVM_ONLY} zfs removed=0 kept=0 unread=1 btrfs removed=0 unmounted=0 kept=0 unread=0"
        )
    );
}

/// The program with one end of a socket as its standard input and output, as systemd does.
fn ask(paths: &Paths, request: &[u8]) -> (Option<i32>, String, String) {
    let (mut client, server) = UnixStream::pair().unwrap();
    let options = [
        ("--state-dir", &paths.state_dir),
        ("--mount-root", &paths.mount_root),
        ("--snapshot-socket", &paths.snapshot_socket),
        ("--mount-socket", &paths.mount_socket),
        ("--history", &paths.history),
        ("--volumes", &paths.volumes),
    ];
    let mut child =
        Command::new(BIN)
            .args(options.iter().flat_map(|(flag, path)| {
                [std::ffi::OsString::from(flag), path.as_os_str().to_owned()]
            }))
            .stdin(Stdio::from(OwnedFd::from(server.try_clone().unwrap())))
            .stdout(Stdio::from(OwnedFd::from(server)))
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
    client.write_all(request).unwrap();
    let mut reply = String::new();
    let _ = client.read_to_string(&mut reply);
    let status = child.wait().unwrap().code();
    let mut said = String::new();
    let mut stderr = child.stderr.take().unwrap();
    stderr.read_to_string(&mut said).unwrap();
    (status, reply, said)
}

#[test]
fn the_program_sweeps_when_it_is_asked_on_its_connection_and_answers_the_counts() {
    let world = World::new("vg0/data\n");
    let mount = world.mount_of(0xab);
    world.fake.lock().unwrap().seed(SNAP, true, Some(&mount));
    let (status, reply, said) = ask(&world.paths, b"sweep\n");
    let counts = "removed=1 unmounted=1 kept=0 failed=0 lookalikes=0 journals=0";
    assert_eq!(
        (status, reply.as_str()),
        (Some(0), format!("SWEPT {counts}\n").as_str()),
        "{said}"
    );
    assert_eq!(said.trim(), format!("sweep asked: {counts}"));
    assert_eq!(world.leftovers(), (vec![], vec![]));
    assert_eq!(world.state_files(), Vec::<String>::new(), "it began no run");
}

#[test]
fn a_sweep_that_cannot_be_made_is_said_to_have_failed_and_one_with_more_words_is_refused() {
    let silent = World::silent("vg0/data\n");
    let (status, reply, said) = ask(&silent.paths, b"sweep\n");
    assert_eq!(
        (status, reply.as_str()),
        (Some(1), "ERR failed\n"),
        "{said}"
    );
    assert!(said.contains("could not be made"), "{said}");
    let world = World::new("vg0/data\n");
    for bad in [&b"sweep now\n"[..], b"sweep vg=vg0 lv=data\n", b"Sweep\n"] {
        let (status, reply, _) = ask(&world.paths, bad);
        assert_eq!((status, reply.as_str()), (Some(1), "ERR refused\n"));
    }
    assert_eq!(world.calls(), 0, "no class was called for any of them");
}
