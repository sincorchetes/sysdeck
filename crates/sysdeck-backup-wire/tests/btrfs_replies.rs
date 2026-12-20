//! The protocol of the classes of Btrfs, from the client: the bounds of what it reads, the sockets, and what
//! the class does when the client is gone.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod btrfs_support;
mod common;

use std::io;
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::time::Duration;

use btrfs_support::*;
use common::Script;
use sysdeck_backup_btrfs::BtrfsRunner;
use sysdeck_backup_snap::RunnerError;
use sysdeck_backup_wire::{
    Class, Connect, MAX_BTRFS_OURS, MAX_BTRFS_REPLY, MAX_MOUNTED, SocketBtrfs, UnixConnect,
    serve_btrfs,
};

fn runner_of(script: Script) -> SocketBtrfs<Script> {
    SocketBtrfs::new(script, Duration::from_millis(400))
}

fn says(reply: &str) -> SocketBtrfs<Script> {
    runner_of(Script {
        reply: reply.as_bytes().to_vec(),
        hang: false,
    })
}

#[test]
fn a_class_that_does_not_answer_in_time_is_a_timeout_and_one_that_says_too_much_is_a_failure() {
    let mut runner = runner_of(Script {
        reply: Vec::new(),
        hang: true,
    });
    assert_eq!(runner.unmount(&at()), Err(RunnerError::TimedOut));
    let long = "x".repeat(MAX_BTRFS_REPLY + 1);
    assert_eq!(says(&long).ours(&top(), &fs()), Err(RunnerError::Failed));
}

#[test]
fn more_rows_than_the_bound_are_not_listed() {
    let row = format!("SNAP {}\n", snap_fields(9));
    for (count, ok) in [(MAX_BTRFS_OURS, true), (MAX_BTRFS_OURS + 1, false)] {
        let reply = format!("OK count={count}\n{}", row.repeat(count));
        assert_eq!(says(&reply).ours(&top(), &fs()).is_ok(), ok, "{count}");
    }
    let mount = "MNT run=00000000000000ab top=0 at=/run/m/00000000000000ab\n";
    for (count, ok) in [(MAX_MOUNTED, true), (MAX_MOUNTED + 1, false)] {
        let reply = format!("OK count={count}\n{}", mount.repeat(count));
        assert_eq!(
            says(&reply).mounted(Path::new("/run/m")).is_ok(),
            ok,
            "{count}"
        );
    }
    let wrong_row = format!("OK count=1\nMNT {}\n", snap_fields(9));
    assert!(
        says(&wrong_row).ours(&top(), &fs()).is_err(),
        "a row of the verb of the listing"
    );
}

#[test]
fn the_longest_reply_there_can_be_is_the_bound_and_no_more() {
    let row = format!("SNAP {}\n", snap_fields(u64::MAX));
    assert!(row.len() <= 352);
    let mount = format!("MNT run=00000000000000ab top=1 at=/{}\n", "a".repeat(254));
    assert!(mount.len() <= 352);
    assert_eq!(MAX_BTRFS_REPLY, "OK count=257\n".len() + 257 * 352);
}

#[test]
fn the_classes_of_btrfs_have_names_and_sockets_that_are_only_there_if_they_were_given() {
    assert_eq!(Class::parse("btrfs-snapshot"), Some(Class::BtrfsSnapshot));
    assert_eq!(Class::parse("btrfs-mount"), Some(Class::BtrfsMount));
    assert_eq!(Class::parse("btrfs"), None);
    let dir = sysdeck_testutil::TempDir::new("btrfs-sockets");
    let paths: Vec<PathBuf> = ["a", "b", "c", "d", "e", "f"]
        .iter()
        .map(|n| dir.path().join(format!("{n}.sock")))
        .collect();
    let _keep: Vec<UnixListener> = paths
        .iter()
        .map(|p| UnixListener::bind(p).unwrap())
        .collect();
    let mut plain = UnixConnect::new(&paths[0], &paths[1]);
    for class in [Class::BtrfsSnapshot, Class::BtrfsMount] {
        assert_eq!(
            plain.open(class).unwrap_err().kind(),
            io::ErrorKind::NotFound
        );
    }
    let mut zfs_only = UnixConnect::new(&paths[0], &paths[1]).with_zfs(&paths[2], &paths[3]);
    assert!(zfs_only.open(Class::ZfsSnapshot).is_ok());
    assert_eq!(
        zfs_only.open(Class::BtrfsMount).unwrap_err().kind(),
        io::ErrorKind::NotFound
    );
    let mut all = UnixConnect::new(&paths[0], &paths[1])
        .with_zfs(&paths[2], &paths[3])
        .with_btrfs(&paths[4], &paths[5]);
    for class in [
        Class::Snapshot,
        Class::Mount,
        Class::ZfsSnapshot,
        Class::ZfsMount,
        Class::BtrfsSnapshot,
        Class::BtrfsMount,
    ] {
        assert!(all.open(class).is_ok(), "{class:?}");
    }
    let mut btrfs_only = UnixConnect::new(&paths[0], &paths[1]).with_btrfs(&paths[4], &paths[5]);
    assert_eq!(
        btrfs_only.open(Class::ZfsMount).unwrap_err().kind(),
        io::ErrorKind::NotFound
    );
    assert!(btrfs_only.open(Class::BtrfsSnapshot).is_ok());
}

/// A way out that is closed: the client went away before the reply.
struct Closed;

impl io::Write for Closed {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        Err(io::ErrorKind::BrokenPipe.into())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn a_client_that_is_gone_when_the_class_answers_does_not_undo_what_was_done_and_the_sweep_has_it() {
    let mut btrfs = world();
    btrfs.mount_top(&fs(), &top()).unwrap();
    let line =
        format!("bcreate top={TOP} fs={FS} subvolume=@home id=256 uuid={HOME} name={NAME}\n");
    let result = serve_btrfs(Class::BtrfsSnapshot, line.as_bytes(), Closed, &mut btrfs);
    assert!(result.is_err(), "the reply could not be written");
    assert_eq!(
        btrfs.snapshots().len(),
        1,
        "the snapshot was made, and the sweep finds it"
    );
    assert_eq!(btrfs.ours(&top(), &fs()).unwrap().len(), 1);
}

#[test]
fn an_inspection_is_read_back_field_by_field_and_a_flag_or_a_number_that_is_not_one_is_a_failure() {
    let reply = |writable: &str, missing: &str| {
        format!(
            "OK id=256 uuid={HOME} writable={writable} missing={missing} free=7 unallocated=8 metadata_free=9 nested=2 inside=3\n"
        )
    };
    let found = says(&reply("0", "5"))
        .inspect(&top(), &fs(), &subvolume())
        .unwrap();
    assert_eq!(
        (
            found.id,
            found.writable,
            found.missing,
            found.free,
            found.unallocated
        ),
        (256, false, 5, 7, 8)
    );
    assert_eq!(
        (found.metadata_free, found.nested, found.mounted_inside),
        (9, 2, 3)
    );
    assert!(
        says(&reply("1", "0"))
            .inspect(&top(), &fs(), &subvolume())
            .unwrap()
            .writable
    );
    for bad in [
        reply("2", "0"),
        reply("yes", "0"),
        reply("1", "-1"),
        reply("1", "01"),
    ] {
        assert_eq!(
            says(&bad).inspect(&top(), &fs(), &subvolume()),
            Err(RunnerError::Failed),
            "{bad}"
        );
    }
    let huge = reply("1", "0").replace("nested=2", "nested=4294967296");
    assert_eq!(
        says(&huge).inspect(&top(), &fs(), &subvolume()),
        Err(RunnerError::Failed)
    );
    let huge = reply("1", "0").replace("inside=3", "inside=4294967296");
    assert_eq!(
        says(&huge).inspect(&top(), &fs(), &subvolume()),
        Err(RunnerError::Failed)
    );
    let max = reply("1", "0").replace("nested=2", "nested=4294967295");
    assert_eq!(
        says(&max)
            .inspect(&top(), &fs(), &subvolume())
            .unwrap()
            .nested,
        u32::MAX
    );
}
