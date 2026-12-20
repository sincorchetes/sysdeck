//! The protocol of the classes of ZFS: the lines, who serves each, and a run of the layer that goes
//! through the sockets as if it did not know.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;
mod zfs_support;

use common::path;
use sysdeck_backup_snap::{RunId, RunnerError, SnapshotName};
use sysdeck_backup_wire::{Class, MAX_OURS, Served, ZfsRequest, serve_zfs};
use sysdeck_backup_zfs::{FakeZfs, SnapRef, Snapshot};
use zfs_support::{LINE, dataset, name, snap, world};

#[test]
fn each_request_is_the_line_it_is_and_reads_back_as_it_was() {
    let at = path("/run/sysdeck-backup/00000000000000ab");
    let all = [
        (
            ZfsRequest::Inspect(dataset()),
            "zinspect dataset=tank/home".to_owned(),
            Class::ZfsSnapshot,
        ),
        (
            ZfsRequest::Create {
                dataset: dataset(),
                name: name(),
            },
            format!("zcreate {LINE}"),
            Class::ZfsSnapshot,
        ),
        (
            ZfsRequest::Hold(snap(77)),
            format!("zhold {LINE} guid=77"),
            Class::ZfsSnapshot,
        ),
        (
            ZfsRequest::Release(snap(77)),
            format!("zrelease {LINE} guid=77"),
            Class::ZfsSnapshot,
        ),
        (
            ZfsRequest::Destroy(snap(0)),
            format!("zdestroy {LINE} guid=0"),
            Class::ZfsSnapshot,
        ),
        (
            ZfsRequest::Ours(dataset()),
            "zours dataset=tank/home".to_owned(),
            Class::ZfsSnapshot,
        ),
        (
            ZfsRequest::Mount {
                snap: snap(77),
                at: at.clone(),
            },
            format!("zmount {LINE} guid=77 at=/run/sysdeck-backup/00000000000000ab"),
            Class::ZfsMount,
        ),
        (
            ZfsRequest::Unmount(at),
            "zunmount at=/run/sysdeck-backup/00000000000000ab".to_owned(),
            Class::ZfsMount,
        ),
    ];
    for (request, text, class) in all {
        assert_eq!(request.encode().unwrap(), format!("{text}\n"));
        assert_eq!(ZfsRequest::decode(&text).unwrap(), request);
        assert_eq!(request.class(), class, "{text}");
        assert!(text.starts_with(request.verb()));
    }
}

#[test]
fn what_is_not_exactly_a_request_is_refused() {
    for bad in [
        "",
        "zinspect",
        "zinspect dataset=",
        "zinspect dataset=tank/ho me",
        "zinspect dataset=tank@snap",
        "zinspect dataset=tank/home extra=1",
        "zinspect  dataset=tank/home",
        "zinspect dataset=tank/home ",
        "zcreate name=sysdeck-bak-20270115T080000Z-00000000000000ab dataset=tank/home",
        "zcreate dataset=tank/home name=daily",
        "zhold dataset=tank/home name=sysdeck-bak-20270115T080000Z-00000000000000ab",
        "zhold dataset=tank/home name=sysdeck-bak-20270115T080000Z-00000000000000ab guid=007",
        "zhold dataset=tank/home name=sysdeck-bak-20270115T080000Z-00000000000000ab guid=-1",
        "zdestroy dataset=tank/home name=sysdeck-bak-20270115T080000Z-00000000000000ab guid=1 recursive=1",
        "zmount dataset=tank/home name=sysdeck-bak-20270115T080000Z-00000000000000ab guid=1 at=relative",
        "zmount dataset=tank/home name=sysdeck-bak-20270115T080000Z-00000000000000ab guid=1 at=/a/../b",
        "zmount dataset=tank/home name=sysdeck-bak-20270115T080000Z-00000000000000ab guid=1 at=/a options=rw",
        "zunmount at=/",
        "zunmount at=-o",
        "zunmount at=/a b",
        "zfs dataset=tank/home",
        "inspect dataset=tank/home",
        "ZINSPECT dataset=tank/home",
    ] {
        assert!(ZfsRequest::decode(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn a_place_that_is_not_plain_is_not_even_written() {
    for bad in ["relative", "/a b", "/a/../b", "/a\n"] {
        assert!(ZfsRequest::Unmount(path(bad)).encode().is_err(), "{bad:?}");
        let request = ZfsRequest::Mount {
            snap: snap(1),
            at: path(bad),
        };
        assert!(request.encode().is_err(), "{bad:?}");
    }
}

fn served(class: Class, line: &str, zfs: &mut FakeZfs) -> (String, Served) {
    let mut out = Vec::new();
    let done = serve_zfs(class, line.as_bytes(), &mut out, zfs).unwrap();
    (String::from_utf8(out).unwrap(), done)
}

#[test]
fn a_class_serves_the_verbs_of_its_job_with_the_runner_and_says_the_reply() {
    let mut zfs = world();
    let (said, done) = served(Class::ZfsSnapshot, "zinspect dataset=tank/home\n", &mut zfs);
    assert_eq!(
        said,
        "OK filesystem=1 guid=5 available=1099511627776 canmount=on encrypted=0 key=0\n"
    );
    assert_eq!(done, Served::Done("zinspect"));
    let (said, _) = served(Class::ZfsSnapshot, &format!("zcreate {LINE}\n"), &mut zfs);
    assert!(said.starts_with(&format!("OK {LINE} guid=")), "{said}");
    let guid = zfs.snapshots()[0].guid;
    for verb in ["zhold", "zrelease", "zdestroy"] {
        let (said, _) = served(
            Class::ZfsSnapshot,
            &format!("{verb} {LINE} guid={guid}\n"),
            &mut zfs,
        );
        assert!(said == "OK\n" || said.starts_with("ERR "), "{verb}: {said}");
    }
    let (said, _) = served(Class::ZfsSnapshot, "zours dataset=tank/home\n", &mut zfs);
    assert_eq!(said, "OK count=0\n");
}

#[test]
fn a_class_refuses_what_is_not_its_job_and_what_is_not_a_request_and_does_not_call_the_runner() {
    let mut zfs = world();
    let at = "zmount dataset=tank/home name=sysdeck-bak-20270115T080000Z-00000000000000ab guid=1 at=/run/x\n";
    for (class, line) in [
        (Class::ZfsSnapshot, at),
        (Class::ZfsMount, "zinspect dataset=tank/home\n"),
        (
            Class::ZfsMount,
            "zcreate dataset=tank/home name=sysdeck-bak-20270115T080000Z-00000000000000ab\n",
        ),
        (Class::Snapshot, "zinspect dataset=tank/home\n"),
        (Class::Mount, "zunmount at=/run/x\n"),
        (Class::ZfsSnapshot, "zinspect dataset=tank/home"),
        (
            Class::ZfsSnapshot,
            "zinspect dataset=tank/home\nzours dataset=tank/home\n",
        ),
        (Class::ZfsSnapshot, "nonsense\n"),
        (Class::ZfsSnapshot, ""),
    ] {
        let (said, done) = served(class, line, &mut zfs);
        assert_eq!(said, "ERR failed\n", "{line:?}");
        assert!(matches!(done, Served::Refused(_)), "{line:?}");
    }
    assert!(
        zfs.log.is_empty(),
        "the runner was never asked: {:?}",
        zfs.log
    );
}

#[test]
fn what_the_runner_says_goes_as_one_of_the_closed_words() {
    for (why, word) in [
        (RunnerError::Failed, "failed"),
        (RunnerError::Gone, "gone"),
        (RunnerError::Busy, "busy"),
        (RunnerError::TimedOut, "timedout"),
    ] {
        let mut zfs = world();
        zfs.fail("inspect", why);
        let (said, done) = served(Class::ZfsSnapshot, "zinspect dataset=tank/home\n", &mut zfs);
        assert_eq!(
            (said.as_str(), done),
            (format!("ERR {word}\n").as_str(), Served::Done("zinspect"))
        );
    }
}

fn crowded(count: u64) -> FakeZfs {
    let mut zfs = world();
    for run in 1..=count {
        let name = SnapshotName::new(1_800_000_000, RunId::new(run)).unwrap();
        zfs.plant(
            &SnapRef {
                snapshot: Snapshot::new(dataset(), name),
                guid: run,
            },
            false,
            None,
        );
    }
    zfs
}

#[test]
fn a_dataset_with_the_most_snapshots_that_are_listed_is_listed_and_one_more_is_not() {
    let (said, _) = served(
        Class::ZfsSnapshot,
        "zours dataset=tank/home\n",
        &mut crowded(MAX_OURS as u64),
    );
    assert!(
        said.starts_with(&format!("OK count={MAX_OURS}\n")),
        "{}",
        &said[..30]
    );
    assert_eq!(said.lines().count(), MAX_OURS + 1);
    let (said, _) = served(
        Class::ZfsSnapshot,
        "zours dataset=tank/home\n",
        &mut crowded(MAX_OURS as u64 + 1),
    );
    assert_eq!(said, "ERR failed\n");
}
