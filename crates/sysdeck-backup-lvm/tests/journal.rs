#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::PathBuf;

use common::name;
use sysdeck_backup_lvm::FileJournal;
use sysdeck_backup_snap::*;
use sysdeck_testutil::TempDir;

fn run(n: u64) -> RunId {
    RunId::new(n)
}

fn snapshot(n: u64) -> SnapshotName {
    SnapshotName::new(1_800_000_000, run(n)).unwrap()
}

fn owned(n: u64, mount: Option<PathBuf>) -> Owned {
    Owned {
        vg: name("vg0"),
        snapshot: snapshot(n),
        mount,
    }
}

struct Place {
    dir: TempDir,
}

impl Place {
    fn new() -> Self {
        Self {
            dir: TempDir::new("journal"),
        }
    }

    fn mounts(&self) -> PathBuf {
        self.dir.path().join("mnt")
    }

    fn journal(&self) -> FileJournal {
        FileJournal::new(self.dir.path(), &self.mounts())
    }

    fn file(&self, n: u64) -> PathBuf {
        self.dir.path().join(format!("{:016x}.state", n))
    }

    fn put(&self, n: u64, text: &str) {
        fs::write(self.file(n), text).unwrap();
    }
}

#[test]
fn what_a_run_will_own_is_written_and_read_back() {
    let place = Place::new();
    let mut journal = place.journal();
    let with_mount = owned(1, Some(place.mounts().join(run(1).to_string())));
    journal.record(run(1), &with_mount).unwrap();
    journal.record(run(2), &owned(2, None)).unwrap();
    let mut listed = journal.list().unwrap();
    listed.sort_by_key(|(id, _)| *id);
    assert_eq!(listed, [(run(1), with_mount), (run(2), owned(2, None))]);
    let mode = fs::metadata(place.file(1)).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o640, "the group reads it, nobody else");
}

#[test]
fn a_write_replaces_the_entry_whole_and_leaves_no_half_file() {
    let place = Place::new();
    let mut journal = place.journal();
    journal.record(run(1), &owned(1, None)).unwrap();
    let mounted = owned(1, Some(place.mounts().join(run(1).to_string())));
    journal.record(run(1), &mounted).unwrap();
    assert_eq!(journal.list().unwrap(), [(run(1), mounted)]);
    let left: Vec<_> = fs::read_dir(place.dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(left.len(), 1, "{left:?}");
    fs::write(
        place.dir.path().join(format!("{}.state.new", run(1))),
        "stale",
    )
    .unwrap();
    journal.record(run(1), &owned(1, None)).unwrap();
}

#[test]
fn clearing_removes_the_entry_and_clearing_nothing_is_fine() {
    let place = Place::new();
    let mut journal = place.journal();
    journal.record(run(1), &owned(1, None)).unwrap();
    journal.clear(run(1)).unwrap();
    journal.clear(run(1)).unwrap();
    assert!(journal.list().unwrap().is_empty());
    fs::create_dir(place.file(9)).unwrap();
    assert_eq!(
        journal.clear(run(9)),
        Err(RunnerError::Failed),
        "a folder is not an entry"
    );
}

#[test]
fn an_entry_that_does_not_say_the_truth_about_its_own_run_is_junk_and_goes() {
    let place = Place::new();
    let own = place.mounts().join(run(1).to_string());
    let good = format!(
        "vg=vg0\nsnapshot={}\nmount={}\n",
        snapshot(1),
        own.display()
    );
    place.put(1, &good);
    // Each one is the file of run `n` and is wrong in exactly one way (the first is the file of
    // one run that names the snapshot of another).
    let bad = |n: u64| {
        let (snap, mounts) = (snapshot(n), place.mounts());
        let mount_of = |id: u64| mounts.join(run(id).to_string()).display().to_string();
        [
            format!("vg=vg0\nsnapshot={}\n", snapshot(n + 1000)),
            format!("vg=-bad\nsnapshot={snap}\n"),
            "vg=vg0\nsnapshot=data\n".to_owned(),
            format!("snapshot={snap}\n"),
            "vg=vg0\n".to_owned(),
            format!("vg=vg0\nvg=vg1\nsnapshot={snap}\n"),
            format!("vg=vg0\nsnapshot={snap}\nsnapshot={snap}\n"),
            format!(
                "vg=vg0\nsnapshot={snap}\nmount={}\nmount={}\n",
                mount_of(n),
                mount_of(n)
            ),
            format!("vg=vg0\nsnapshot={snap}\nextra=1\n"),
            format!("vg=vg0\nsnapshot={snap}\nmount=/\n"),
            format!("vg=vg0\nsnapshot={snap}\nmount={}/x\n", mount_of(n)),
            format!("vg=vg0\nsnapshot={snap}\nmount={}\n", mount_of(n + 1)),
            "no equals sign\n".to_owned(),
            String::new(),
        ]
    };
    for index in 0..bad(0).len() {
        let n = 100 + index as u64;
        place.put(n, &bad(n)[index]);
    }
    // The same text that passes when it is right: one of each key, the mount of its own run.
    place.put(
        2,
        &format!(
            "vg=vg0\nsnapshot={}\nmount={}\n",
            snapshot(2),
            place.mounts().join(run(2).to_string()).display()
        ),
    );
    let mut journal = place.journal();
    let listed = journal.list().unwrap();
    let mut ids: Vec<_> = listed.iter().map(|(id, _)| *id).collect();
    ids.sort();
    assert_eq!(ids, [run(1), run(2)], "{listed:?}");
    let left = fs::read_dir(place.dir.path()).unwrap().count();
    assert_eq!(
        left, 2,
        "the junk was removed so that it cannot crowd out what matters"
    );
}

#[test]
fn a_file_that_is_too_big_a_link_or_not_named_for_a_run_is_not_an_entry() {
    let place = Place::new();
    place.put(
        1,
        &format!("vg=vg0\nsnapshot={}\n{}", snapshot(1), "#".repeat(8192)),
    );
    symlink("/etc/hostname", place.file(2)).unwrap();
    fs::write(place.dir.path().join("README"), "x").unwrap();
    fs::write(place.dir.path().join("notarunid.state"), "x").unwrap();
    fs::write(place.dir.path().join("0000000000000003.lock"), "").unwrap();
    assert!(place.journal().list().unwrap().is_empty());
    assert!(place.dir.path().join("README").exists());
    assert!(
        place.dir.path().join("0000000000000003.lock").exists(),
        "only entries are touched"
    );
}

#[test]
fn the_list_is_bounded_and_a_missing_folder_is_an_error() {
    let place = Place::new();
    for n in 0..(MAX_JOURNALS as u64 + 50) {
        place.put(n, &format!("vg=vg0\nsnapshot={}\n", snapshot(n)));
    }
    let listed = place.journal().list().unwrap();
    assert_eq!(
        listed.len(),
        MAX_JOURNALS + 1,
        "one more than the bound, so the sweep can count the rest"
    );
    let mut missing = FileJournal::new(&place.dir.path().join("nope"), &place.mounts());
    assert_eq!(missing.list(), Err(RunnerError::Failed));
}
