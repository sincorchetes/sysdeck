//! The protocol of the classes of Btrfs, from the side of the class: what it serves, what it refuses and
//! what it says, with the bounds of a listing.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod btrfs_support;
mod common;

use btrfs_support::*;
use common::path;
use sysdeck_backup_btrfs::FakeBtrfs;
use sysdeck_backup_snap::{RunId, RunnerError};
use sysdeck_backup_wire::{Class, MAX_BTRFS_OURS, MAX_MOUNTED, Served, serve_btrfs};

fn served(class: Class, line: &str, btrfs: &mut FakeBtrfs) -> (String, Served) {
    let mut out = Vec::new();
    let done = serve_btrfs(class, line.as_bytes(), &mut out, btrfs).unwrap();
    (String::from_utf8(out).unwrap(), done)
}

#[test]
fn a_class_serves_the_verbs_of_its_job_with_the_runner_and_says_the_reply() {
    let mut btrfs = world();
    let (said, done) = served(
        Class::BtrfsMount,
        &format!("bmounttop fs={FS} at={TOP}\n"),
        &mut btrfs,
    );
    assert_eq!((said.as_str(), done), ("OK\n", Served::Done("bmounttop")));
    let (said, done) = served(
        Class::BtrfsSnapshot,
        &format!("binspect top={TOP} fs={FS} subvolume=@home\n"),
        &mut btrfs,
    );
    assert_eq!(
        said,
        format!(
            "OK id=256 uuid={HOME} writable=1 missing=0 free={} unallocated={} metadata_free={} nested=0 inside=0\n",
            1u64 << 40,
            1u64 << 39,
            1u64 << 30
        )
    );
    assert_eq!(done, Served::Done("binspect"));
    let (said, _) = served(
        Class::BtrfsSnapshot,
        &format!("bcreate top={TOP} fs={FS} subvolume=@home id=256 uuid={HOME} name={NAME}\n"),
        &mut btrfs,
    );
    let made = btrfs.snapshots()[0].clone();
    assert_eq!(
        said,
        format!(
            "OK fs={FS} name={NAME} id={} uuid={} parent={HOME}\n",
            made.id, made.uuid
        )
    );
    let (said, _) = served(
        Class::BtrfsSnapshot,
        &format!("bours top={TOP} fs={FS}\n"),
        &mut btrfs,
    );
    assert_eq!(
        said,
        format!(
            "OK count=1\nSNAP fs={FS} name={NAME} id={} uuid={} parent={HOME}\n",
            made.id, made.uuid
        )
    );
    let (said, _) = served(
        Class::BtrfsMount,
        "bmounted dir=/run/sysdeck-backup-mnt\n",
        &mut btrfs,
    );
    assert_eq!(
        said,
        format!("OK count=1\nMNT run=00000000000000ab top=1 at={TOP}\n")
    );
    for verb in ["bmountsnap", "bunmount", "bdestroy"] {
        let (class, line) = match verb {
            "bmountsnap" => (
                Class::BtrfsMount,
                format!(
                    "bmountsnap fs={FS} name={NAME} id={} uuid={} parent={HOME} top={TOP} at={AT}\n",
                    made.id, made.uuid
                ),
            ),
            "bunmount" => (Class::BtrfsMount, format!("bunmount at={AT}\n")),
            _ => (
                Class::BtrfsSnapshot,
                format!(
                    "bdestroy fs={FS} name={NAME} id={} uuid={} parent={HOME} top={TOP}\n",
                    made.id, made.uuid
                ),
            ),
        };
        let (said, done) = served(class, &line, &mut btrfs);
        assert_eq!(said, "OK\n", "{verb}");
        assert_eq!(
            done,
            Served::Done(match verb {
                "bmountsnap" => "bmountsnap",
                "bunmount" => "bunmount",
                _ => "bdestroy",
            })
        );
    }
}

#[test]
fn a_class_refuses_what_is_not_its_job_and_what_is_not_a_request_and_does_not_call_the_runner() {
    let mut btrfs = world();
    let mount = format!("bmounttop fs={FS} at={TOP}\n");
    let inspect = format!("binspect top={TOP} fs={FS} subvolume=@home\n");
    for (class, line) in [
        (Class::BtrfsSnapshot, mount.as_str()),
        (Class::BtrfsMount, inspect.as_str()),
        (Class::Snapshot, inspect.as_str()),
        (Class::Mount, mount.as_str()),
        (Class::ZfsSnapshot, inspect.as_str()),
        (Class::ZfsMount, mount.as_str()),
        (Class::BtrfsSnapshot, inspect.trim_end()),
        (
            Class::BtrfsSnapshot,
            "binspect top=/a fs=x subvolume=@home\nbours top=/a fs=x\n",
        ),
        (Class::BtrfsSnapshot, "nonsense\n"),
        (Class::BtrfsSnapshot, ""),
    ] {
        let (said, done) = served(class, line, &mut btrfs);
        assert_eq!(said, "ERR failed\n", "{line:?}");
        assert!(matches!(done, Served::Refused(_)), "{line:?}");
    }
    assert!(
        btrfs.log.is_empty(),
        "the runner was never asked: {:?}",
        btrfs.log
    );
}

#[test]
fn the_classes_of_lvm_and_zfs_do_not_serve_the_verbs_of_btrfs_and_the_other_way_round() {
    let mut zfs = sysdeck_backup_zfs::FakeZfs::new();
    let mut out = Vec::new();
    let done = sysdeck_backup_wire::serve_zfs(
        Class::ZfsSnapshot,
        format!("binspect top={TOP} fs={FS} subvolume=@home\n").as_bytes(),
        &mut out,
        &mut zfs,
    )
    .unwrap();
    assert!(matches!(done, Served::Refused(_)));
    let mut btrfs = world();
    let (said, done) = served(
        Class::BtrfsSnapshot,
        "zinspect dataset=tank/home\n",
        &mut btrfs,
    );
    assert_eq!(said, "ERR failed\n");
    assert!(matches!(done, Served::Refused(_)));
}

#[test]
fn what_the_runner_says_goes_as_one_of_the_closed_words() {
    for (why, word) in [
        (RunnerError::Failed, "failed"),
        (RunnerError::Gone, "gone"),
        (RunnerError::Busy, "busy"),
        (RunnerError::TimedOut, "timedout"),
    ] {
        let mut btrfs = world();
        btrfs.fail("mount_top", why);
        let (said, done) = served(
            Class::BtrfsMount,
            &format!("bmounttop fs={FS} at={TOP}\n"),
            &mut btrfs,
        );
        assert_eq!(
            (said.as_str(), done),
            (format!("ERR {word}\n").as_str(), Served::Done("bmounttop"))
        );
    }
}

fn crowded_snapshots(count: u64) -> FakeBtrfs {
    let mut btrfs = world();
    btrfs.plant_top(&fs(), &top());
    for run in 1..=count {
        let mut planted = snap(run + 1000);
        planted.name =
            sysdeck_backup_snap::SnapshotName::new(1_800_000_000, RunId::new(run)).unwrap();
        btrfs.plant(&planted, None, None);
    }
    btrfs
}

#[test]
fn a_file_system_with_the_most_snapshots_that_are_listed_is_listed_and_one_more_is_not() {
    let line = format!("bours top={TOP} fs={FS}\n");
    let (said, _) = served(
        Class::BtrfsSnapshot,
        &line,
        &mut crowded_snapshots(MAX_BTRFS_OURS as u64),
    );
    assert!(
        said.starts_with(&format!("OK count={MAX_BTRFS_OURS}\n")),
        "{}",
        &said[..30]
    );
    assert_eq!(said.lines().count(), MAX_BTRFS_OURS + 1);
    let (said, _) = served(
        Class::BtrfsSnapshot,
        &line,
        &mut crowded_snapshots(MAX_BTRFS_OURS as u64 + 1),
    );
    assert_eq!(said, "ERR failed\n");
}

#[test]
fn the_most_mounts_of_runs_are_listed_and_one_more_is_not() {
    let crowded = |count: u64| {
        let mut btrfs = world();
        for run in 1..=count {
            btrfs.plant_top(&fs(), &path(&format!("/run/sysdeck-backup-mnt/{run:016x}")));
        }
        btrfs
    };
    let line = "bmounted dir=/run/sysdeck-backup-mnt\n";
    let (said, _) = served(Class::BtrfsMount, line, &mut crowded(MAX_MOUNTED as u64));
    assert!(said.starts_with(&format!("OK count={MAX_MOUNTED}\n")));
    assert_eq!(said.lines().count(), MAX_MOUNTED + 1);
    let (said, _) = served(
        Class::BtrfsMount,
        line,
        &mut crowded(MAX_MOUNTED as u64 + 1),
    );
    assert_eq!(said, "ERR failed\n");
}
