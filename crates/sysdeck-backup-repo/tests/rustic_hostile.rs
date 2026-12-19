//! A damaged or hostile repository and hostile sources: errors and reports, never a panic,
//! and never a delete.

mod common;

use common::{Real, files_under, password, repo_path};
use std::{fs, path::Path};
use sysdeck_backup_repo::{
    BackupSpec, CheckScope, KeepPolicy, Pattern, Planned, RepoError, Repository, RusticRepository,
    Skip, SourceRoot, TreePath, contract::Harness,
};

fn truncate(file: &Path) {
    let len = fs::metadata(file).unwrap().len();
    fs::OpenOptions::new()
        .write(true)
        .open(file)
        .unwrap()
        .set_len(len / 2)
        .unwrap();
}

fn keep_one() -> KeepPolicy {
    KeepPolicy::new(1, 0, 0, 0, 0).unwrap()
}

fn two_snapshots(real: &mut Real) {
    for content in [b"first", b"other"] {
        real.put(&[("f.txt", content)]);
        real.backup();
    }
}

#[test]
fn a_truncated_pack_is_found_by_a_check_that_reads_data() {
    let mut real = Real::new();
    real.put(&[("big", &vec![7u8; 200_000])]);
    let info = real.backup();
    let packs = files_under(&real.repo_dir().join("data"));
    assert!(!packs.is_empty());
    packs.iter().for_each(|p| truncate(p));

    let report = real
        .repo
        .check(CheckScope::read_data(100).unwrap())
        .unwrap();
    assert!(report.errors > 0, "{report:?}");
    let file = real.root().in_snapshot().join("big").unwrap();
    assert!(real.repo.read_file_at(&info.id, &file, 0, 1000).is_err());
}

#[test]
fn a_missing_index_stops_retention_before_anything_is_deleted() {
    let mut real = Real::new();
    two_snapshots(&mut real);
    for index in files_under(&real.repo_dir().join("index")) {
        fs::remove_file(index).unwrap();
    }
    let pin = real.repo.pin();
    let planned = real.repo.plan_retention(&keep_one(), &pin).unwrap();
    assert_eq!(planned, Planned::Skipped(Skip::CheckFailed));
    assert_eq!(real.repo.snapshots().unwrap().len(), 2);
}

#[test]
fn a_damaged_config_or_key_does_not_open() {
    for damaged in ["config", "keys"] {
        let real = Real::new();
        let target = real.repo_dir().join(damaged);
        let file = if target.is_dir() {
            files_under(&target).remove(0)
        } else {
            target
        };
        fs::write(&file, b"this is not a repository file").unwrap();
        let opened = RusticRepository::open(&repo_path(real.dir.path()), &password());
        assert!(opened.is_err(), "{damaged}");
    }
}

#[test]
fn an_unmounted_destination_is_skipped_and_nothing_is_deleted() {
    let mut real = Real::new();
    two_snapshots(&mut real);
    let pin = real.repo.pin();
    let aside = real.dir.path().join("aside");
    fs::rename(real.repo_dir(), &aside).unwrap();
    let gone = real.repo.plan_retention(&keep_one(), &pin).unwrap();
    assert_eq!(gone, Planned::Skipped(Skip::Unreachable));
    fs::create_dir(real.repo_dir()).unwrap();
    let empty = real.repo.plan_retention(&keep_one(), &pin).unwrap();
    assert_eq!(empty, Planned::Skipped(Skip::Unreachable));
    fs::remove_dir(real.repo_dir()).unwrap();
    fs::rename(aside, real.repo_dir()).unwrap();
    assert_eq!(real.repo.snapshots().unwrap().len(), 2);
}

#[test]
fn the_marker_must_be_a_regular_file_with_the_id() {
    let mut real = Real::new();
    two_snapshots(&mut real);
    let pin = real.repo.pin();
    let marker = real.repo_dir().join("sysdeck-marker");
    let copy = real.dir.path().join("marker-copy");
    fs::rename(&marker, &copy).unwrap();
    std::os::unix::fs::symlink(&copy, &marker).unwrap();
    let planned = real.repo.plan_retention(&keep_one(), &pin).unwrap();
    assert_eq!(planned, Planned::Skipped(Skip::MarkerMissing));
    fs::remove_file(&marker).unwrap();
    fs::write(&marker, b"not the id").unwrap();
    let planned = real.repo.plan_retention(&keep_one(), &pin).unwrap();
    assert_eq!(planned, Planned::Skipped(Skip::MarkerMissing));
    assert_eq!(real.repo.snapshots().unwrap().len(), 2);
}

#[test]
fn a_lock_of_another_tool_stops_retention_and_a_leftover_file_of_ours_does_not() {
    let mut real = Real::new();
    two_snapshots(&mut real);
    let pin = real.repo.pin();
    // The lock of ours is a `flock`: a file that is left behind (a run that was killed) holds
    // nothing, since the kernel let go of it with the process.
    fs::write(real.repo_dir().join("sysdeck-lock"), b"").unwrap();
    let planned = real.repo.plan_retention(&keep_one(), &pin).unwrap();
    assert!(matches!(planned, Planned::Ready(_)), "{planned:?}");
    // A file in `locks/` is what restic and the program of rustic leave while they write.
    fs::create_dir_all(real.repo_dir().join("locks")).unwrap();
    fs::write(real.repo_dir().join("locks").join("a-lock"), b"x").unwrap();
    let planned = real.repo.plan_retention(&keep_one(), &pin).unwrap();
    assert_eq!(planned, Planned::Skipped(Skip::Locked));
    assert_eq!(real.repo.snapshots().unwrap().len(), 2);
}

#[test]
fn a_lock_taken_after_the_plan_stops_the_apply_and_ours_is_released() {
    let mut real = Real::new();
    two_snapshots(&mut real);
    let pin = real.repo.pin();
    let Planned::Ready(plan) = real.repo.plan_retention(&keep_one(), &pin).unwrap() else {
        panic!("guards should pass");
    };
    let lock = real.repo_dir().join("sysdeck-lock");
    let held = fs::File::options()
        .create(true)
        .append(true)
        .open(&lock)
        .unwrap();
    held.lock().unwrap();
    let skipped = real.repo.apply_retention(&plan).unwrap();
    assert_eq!(
        skipped,
        sysdeck_backup_repo::Retention::Skipped(Skip::Locked)
    );
    assert_eq!(
        real.repo.snapshots().unwrap_err(),
        sysdeck_backup_repo::RepoError::Busy
    );
    drop(held);
    real.repo.apply_retention(&plan).unwrap();
    assert_eq!(
        real.repo.snapshots().unwrap().len(),
        1,
        "and nothing holds it after the run"
    );
}

#[test]
fn each_group_of_paths_keeps_its_own_newest() {
    let mut real = Real::new();
    let other = real.dir.path().join("other");
    fs::create_dir(&other).unwrap();
    let other_root = SourceRoot::new(other.to_str().unwrap()).unwrap();
    for n in 0..2 {
        real.put(&[("f", &[n])]);
        real.backup();
        real.repo
            .backup(&BackupSpec::new(other_root.clone()))
            .unwrap();
    }
    let pin = real.repo.pin();
    let Planned::Ready(plan) = real.repo.plan_retention(&keep_one(), &pin).unwrap() else {
        panic!("guards should pass");
    };
    assert_eq!((plan.forget().len(), plan.keep()), (2, 2));
}

#[test]
fn a_big_file_is_read_in_chunks_and_matches() {
    let mut real = Real::new();
    let data: Vec<u8> = (0..3_000_000u32)
        .map(|n| (n.wrapping_mul(2_654_435_761) >> 24) as u8)
        .collect();
    real.put(&[("big.bin", &data)]);
    let info = real.backup();
    let file = real.root().in_snapshot().join("big.bin").unwrap();
    let mut read = Vec::new();
    while read.len() < data.len() {
        let chunk = real
            .repo
            .read_file_at(&info.id, &file, read.len() as u64, 1 << 20)
            .unwrap();
        assert!(chunk.len() <= 1 << 20 && !chunk.is_empty());
        read.extend(chunk);
    }
    assert!(read == data, "the bytes read are not the bytes saved");
}

#[test]
fn hostile_names_and_depth_in_the_source_are_survived() {
    let mut real = Real::new();
    let long = "n".repeat(255);
    let deep = "d/".repeat(60) + "leaf";
    real.put(&[
        ("plain", b"1"),
        ("line\nbreak", b"2"),
        (&long, b"3"),
        (&deep, b"4"),
        ("esc\x1b[2J", b"5"),
    ]);
    let info = real.backup();
    let top = real
        .repo
        .list_dir(&info.id, &real.root().in_snapshot())
        .unwrap();
    // The library writes a newline as the two characters `\n` in a name, and a name with a
    // backslash or a control character cannot be addressed: both are left out and counted.
    assert_eq!(top.hidden_names, 2);
    let names: Vec<_> = top.entries.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, ["d", long.as_str(), "plain"]);
    let leaf = TreePath::new(&format!("{}/{deep}", real.root().in_snapshot().as_str())).unwrap();
    assert_eq!(
        real.repo.read_file_at(&info.id, &leaf, 0, 10).unwrap(),
        b"4"
    );
    assert!(
        TreePath::root().join("a\0b").is_err(),
        "a name with a NUL is not a name"
    );
}

#[test]
fn the_most_excludes_of_the_most_bytes_still_back_up() {
    let mut real = Real::new();
    real.put(&[("keep", b"1"), ("drop.tmp", b"2")]);
    let mut spec = BackupSpec::new(real.root());
    for n in 0..255 {
        let pattern = format!("{n:03}{}", "x".repeat(509));
        spec = spec.exclude(Pattern::new(&pattern).unwrap()).unwrap();
    }
    spec = spec.exclude(Pattern::new("*.tmp").unwrap()).unwrap();
    let info = real.repo.backup(&spec).unwrap();
    let top = real
        .repo
        .list_dir(&info.id, &real.root().in_snapshot())
        .unwrap();
    assert_eq!(top.entries.len(), 1);
}

#[test]
fn a_path_is_stored_as_asked_not_as_read() {
    let mut real = Real::new();
    real.put(&[("a", b"1")]);
    let stored = SourceRoot::new("/etc/pretend").unwrap();
    let info = real
        .repo
        .backup(&BackupSpec::new(real.root()).stored_as(stored))
        .unwrap();
    assert_eq!(info.paths, ["/etc/pretend"]);
    let dir = TreePath::new("etc/pretend").unwrap();
    assert_eq!(real.repo.list_dir(&info.id, &dir).unwrap().entries.len(), 1);
    let read = real.repo.list_dir(&info.id, &real.root().in_snapshot());
    assert_eq!(read.map(|_| ()), Err(RepoError::NotFound));
}
