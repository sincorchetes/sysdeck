//! The class that restores, on a fake repository and a folder of its own: who it gives to, what it
//! refuses, where the folder ends up and what it leaves behind.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::PathBuf;

use sysdeck_backup_capture::{People, RepoRestorer};
use sysdeck_backup_repo::{
    BackupSpec, FakeRepository, Password, Record, RepoId, Repository, SnapshotId, SourceRoot,
    TreePath,
};
use sysdeck_backup_restore::{Dir, Limits};
use sysdeck_backup_snap::RunId;
use sysdeck_backup_wire::{RestoreFailure, RestoreRequest, Restorer};
use sysdeck_testutil::TempDir;

struct World {
    dir: TempDir,
    restorer: RepoRestorer<FakeRepository>,
    snapshot: SnapshotId,
    id: String,
    uid: u32,
    gid: u32,
}

/// Only this user can be given anything, which is what a test can do without the capability.
fn people(uid: u32, gid: u32) -> People {
    People {
        uids: uid..uid + 1,
        gids: gid..gid + 1,
        except: Vec::new(),
    }
}

fn world(limits: Option<Limits>) -> World {
    let dir = TempDir::new("restorer");
    let root = dir.path().join("restore");
    fs::create_dir(&root).unwrap();
    let mut repo = FakeRepository::init(&Password::new("pw".into()).unwrap());
    let source = SourceRoot::new("/work/data").unwrap();
    repo.seed_records(
        &source,
        &[
            ("top/a.txt", Record::file(b"hello").mode(0o4755)),
            ("top/sub/b.txt", Record::file(b"bee")),
            ("top/l", Record::symlink("a.txt")),
            ("top/out", Record::symlink("/etc/shadow")),
        ],
    );
    let snapshot = repo
        .backup(&BackupSpec::new(source).stored_as(SourceRoot::new("/").unwrap()))
        .unwrap()
        .id;
    let id = repo
        .node(&snapshot, &TreePath::new("top").unwrap())
        .unwrap()
        .id
        .unwrap();
    let pinned = repo.pin().id;
    let me = fs::metadata(dir.path()).unwrap();
    let mut restorer = RepoRestorer::new(repo, pinned, &root, people(me.uid(), me.gid()));
    if let Some(limits) = limits {
        restorer = restorer.with_limits(limits);
    }
    World {
        dir,
        restorer,
        snapshot,
        id: id.as_str().to_owned(),
        uid: me.uid(),
        gid: me.gid(),
    }
}

impl World {
    fn root(&self) -> PathBuf {
        self.dir.path().join("restore")
    }

    fn request(&self, run: u64) -> RestoreRequest {
        RestoreRequest {
            run: RunId::new(run),
            snapshot: self.snapshot.as_str().to_owned(),
            id: self.id.clone(),
            uid: self.uid,
            gid: self.gid,
            path: "/top".to_owned(),
        }
    }

    fn left(&self) -> Vec<String> {
        fn walk(base: &std::path::Path, at: &std::path::Path, out: &mut Vec<String>) {
            let Ok(entries) = fs::read_dir(at) else {
                return;
            };
            for entry in entries {
                let path = entry.unwrap().path();
                out.push(path.strip_prefix(base).unwrap().display().to_string());
                if fs::symlink_metadata(&path).unwrap().is_dir() {
                    walk(base, &path, out);
                }
            }
        }
        let mut out = Vec::new();
        walk(&self.root(), &self.root(), &mut out);
        out.sort();
        out
    }
}

#[test]
fn a_restore_ends_in_the_folder_of_the_person_whole_shut_and_theirs_and_leaves_no_work_behind() {
    let mut w = world(None);
    let counts = w.restorer.restore(&w.request(0xab)).unwrap();
    assert_eq!(
        (
            counts.files,
            counts.folders,
            counts.links,
            counts.links_skipped
        ),
        (2, 2, 1, 1)
    );
    assert_eq!((counts.special_bits_cleared, counts.bytes), (1, 8));
    let place = w.root().join(w.uid.to_string()).join("00000000000000ab");
    assert_eq!(fs::read(place.join("top/a.txt")).unwrap(), b"hello");
    assert_eq!(fs::read(place.join("top/sub/b.txt")).unwrap(), b"bee");
    assert_eq!(
        fs::read_link(place.join("top/l")).unwrap().to_str(),
        Some("a.txt")
    );
    let mode = |p: &std::path::Path| fs::symlink_metadata(p).unwrap().permissions().mode() & 0o7777;
    assert_eq!(
        mode(&place),
        0o700,
        "the folder of the run is shut to everybody else"
    );
    assert_eq!(
        mode(&w.root().join(w.uid.to_string())),
        0o711,
        "and the folder of the person is entered and not listed"
    );
    assert_eq!(
        mode(&place.join("top/a.txt")),
        0o755,
        "without the setuid bit"
    );
    assert_eq!(fs::metadata(&place).unwrap().uid(), w.uid);
    let left = w.left();
    assert!(
        left.iter()
            .all(|p| !p.contains("00000000000000ab") || p.starts_with(&w.uid.to_string())),
        "{left:?}"
    );
    assert_eq!(
        fs::read_dir(w.root().join(".work")).unwrap().count(),
        0,
        "no work is left"
    );
}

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
            w.restorer.restore(&request),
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
    assert_eq!(wrong.restore(&w.request(2)), Err(RestoreFailure::Refused));
    let changed = RestoreRequest {
        id: "0".repeat(64),
        ..w.request(3)
    };
    assert_eq!(w.restorer.restore(&changed), Err(RestoreFailure::Changed));
    let missing = RestoreRequest {
        snapshot: "f".repeat(64),
        ..w.request(4)
    };
    assert_eq!(w.restorer.restore(&missing), Err(RestoreFailure::Changed));
    let nothing = RestoreRequest {
        path: "/nothing".to_owned(),
        ..w.request(5)
    };
    assert_eq!(w.restorer.restore(&nothing), Err(RestoreFailure::Changed));
    for text in ["not hex", "ABC"] {
        let bad = RestoreRequest {
            snapshot: text.to_owned(),
            ..w.request(6)
        };
        assert_eq!(
            w.restorer.restore(&bad),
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
        w.restorer.restore(&w.request(7)),
        Err(RestoreFailure::Limit)
    );
    let left = w.left();
    assert!(left.iter().all(|p| p == ".work"), "{left:?}");
}

#[test]
fn a_run_is_used_once_and_what_it_made_is_never_replaced() {
    let mut w = world(None);
    w.restorer.restore(&w.request(0xcd)).unwrap();
    let place = w.root().join(w.uid.to_string()).join("00000000000000cd");
    fs::write(place.join("note"), b"the person's own").unwrap();
    assert_eq!(
        w.restorer.restore(&w.request(0xcd)),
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
    w.restorer.restore(&w.request(0x11)).unwrap();
    assert!(!work.join("dead").exists(), "what nobody holds is taken");
    assert_eq!(
        fs::read(work.join("alive/file")).unwrap(),
        b"in use",
        "what somebody holds is not"
    );
    drop(held);
    w.restorer.restore(&w.request(0x12)).unwrap();
    assert!(
        !work.join("alive").exists(),
        "and when it is let go, it is taken"
    );
}
