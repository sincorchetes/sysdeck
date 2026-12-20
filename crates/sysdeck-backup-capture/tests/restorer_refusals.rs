//! The class that restores, the refusals and what a cut leaves: on a fake repository and a folder of its own.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod restorer_world;

use std::fs;
use std::os::unix::fs::MetadataExt;

use restorer_world::{people, world};
use sysdeck_backup_capture::{People, RepoRestorer};
use sysdeck_backup_repo::{FakeRepository, Password, RepoId};
use sysdeck_backup_restore::{Dir, Limits};
use sysdeck_backup_wire::{RestoreFailure, RestoreRequest, Restorer};

#[test]
fn it_gives_only_to_a_person_and_never_to_the_system_or_to_itself() {
    let mut w = world(None);
    for (uid, gid) in [
        (0, w.gid),
        (w.uid + 1, w.gid),
        (w.uid, 0),
        (w.uid, w.gid + 1),
        (u32::MAX, w.gid),
    ] {
        let request = RestoreRequest {
            uid,
            gid,
            ..w.request(1)
        };
        assert_eq!(
            w.restorer.restore(&request, &mut |_| {}),
            Err(RestoreFailure::Refused),
            "{uid}:{gid}"
        );
    }
    assert!(
        w.left().is_empty(),
        "nothing was made for a request that was refused: {:?}",
        w.left()
    );
    let system = People::of_the_system();
    assert_eq!(system.uids, 1000..60_000);
    assert_eq!(system.gids, 100..60_000);
    assert_eq!(system.except, [rustix::process::getuid().as_raw()]);
}

#[test]
fn a_repository_that_is_not_the_pinned_one_and_what_is_not_confirmed_are_refused_and_leave_nothing()
{
    let mut w = world(None);
    let other = RepoId::new(&"2".repeat(64)).unwrap();
    let me = fs::metadata(w.dir.path()).unwrap();
    let mut wrong = RepoRestorer::new(
        FakeRepository::init(&Password::new("pw".into()).unwrap()),
        other,
        &w.root(),
        people(me.uid(), me.gid()),
    );
    assert_eq!(
        wrong.restore(&w.request(2), &mut |_| {}),
        Err(RestoreFailure::Refused)
    );
    let changed = RestoreRequest {
        id: "0".repeat(64),
        ..w.request(3)
    };
    assert_eq!(
        w.restorer.restore(&changed, &mut |_| {}),
        Err(RestoreFailure::Changed)
    );
    let missing = RestoreRequest {
        snapshot: "f".repeat(64),
        ..w.request(4)
    };
    assert_eq!(
        w.restorer.restore(&missing, &mut |_| {}),
        Err(RestoreFailure::Missing)
    );
    let nothing = RestoreRequest {
        path: "/nothing".to_owned(),
        ..w.request(5)
    };
    assert_eq!(
        w.restorer.restore(&nothing, &mut |_| {}),
        Err(RestoreFailure::Missing)
    );
    for text in ["not hex", "ABC"] {
        let bad = RestoreRequest {
            snapshot: text.to_owned(),
            ..w.request(6)
        };
        assert_eq!(
            w.restorer.restore(&bad, &mut |_| {}),
            Err(RestoreFailure::Refused),
            "{text}"
        );
    }
    let left = w.left();
    assert!(
        left.iter().all(|p| p == ".work"),
        "only the empty work folder: {left:?}"
    );
}

#[test]
fn a_restore_that_goes_over_a_limit_says_so_and_takes_back_all_it_did() {
    let mut w = world(Some(Limits {
        entries: 2,
        ..Limits::default()
    }));
    assert_eq!(
        w.restorer.restore(&w.request(7), &mut |_| {}),
        Err(RestoreFailure::Limit)
    );
    let left = w.left();
    assert!(left.iter().all(|p| p == ".work"), "{left:?}");
}

#[test]
fn a_run_is_used_once_and_what_it_made_is_never_replaced() {
    let mut w = world(None);
    w.restorer.restore(&w.request(0xcd), &mut |_| {}).unwrap();
    let place = w.root().join(w.uid.to_string()).join("00000000000000cd");
    fs::write(place.join("note"), b"the person's own").unwrap();
    assert_eq!(
        w.restorer.restore(&w.request(0xcd), &mut |_| {}),
        Err(RestoreFailure::Failed)
    );
    assert_eq!(fs::read(place.join("note")).unwrap(), b"the person's own");
    assert_eq!(
        fs::read(place.join("top/a.txt")).unwrap(),
        b"hello",
        "and the first is as it was"
    );
    assert_eq!(fs::read_dir(w.root().join(".work")).unwrap().count(), 0);
}

#[test]
fn what_a_killed_restore_left_is_taken_by_the_next_and_what_is_running_is_not() {
    let mut w = world(None);
    let work = w.root().join(".work");
    fs::create_dir_all(work.join("dead/sub")).unwrap();
    fs::write(work.join("dead/sub/half"), b"half a file").unwrap();
    fs::write(work.join("dead/.sysdeck-restore-00000000000000ee-1"), b"x").unwrap();
    fs::create_dir_all(work.join("alive")).unwrap();
    fs::write(work.join("alive/file"), b"in use").unwrap();
    let held = Dir::open(&work.join("alive")).unwrap();
    assert_eq!(held.take_alone(), Ok(true));
    w.restorer.restore(&w.request(0x11), &mut |_| {}).unwrap();
    assert!(!work.join("dead").exists(), "what nobody holds is taken");
    assert_eq!(
        fs::read(work.join("alive/file")).unwrap(),
        b"in use",
        "what somebody holds is not"
    );
    drop(held);
    w.restorer.restore(&w.request(0x12), &mut |_| {}).unwrap();
    assert!(
        !work.join("alive").exists(),
        "and when it is let go, it is taken"
    );
}
