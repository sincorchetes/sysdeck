//! What `rustic_core` 0.14.0 itself does, measured: the facts that the serialization of
//! `docs/design/backups.md` stands on. If the library changes one of them, a test here fails and
//! the design has to be looked at again.

mod common;

use std::{
    fs,
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::Duration,
};

use common::{Real, files_under};
use sysdeck_backup_repo::{
    BackupSpec, CheckScope, KeepPolicy, Planned, Repository, Retention, SourceRoot,
};

fn random_bytes(seed: u64, len: usize) -> Vec<u8> {
    let mut state = seed | 1;
    (0..len)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 24) as u8
        })
        .collect()
}

/// A source with `files` files of `len` bytes each that differ from the ones of other seeds.
fn fill(real: &mut Real, seed: u64, files: usize, len: usize) {
    let src = real.source_dir();
    let _ = fs::remove_dir_all(&src);
    fs::create_dir(&src).unwrap();
    for n in 0..files {
        fs::write(
            src.join(format!("f{n}")),
            random_bytes(seed * 1000 + n as u64, len),
        )
        .unwrap();
    }
}

fn keep_one() -> KeepPolicy {
    KeepPolicy::new(1, 0, 0, 0, 0).unwrap()
}

#[test]
fn the_library_makes_no_locks_folder_in_a_backup_a_check_or_a_prune() {
    let mut real = Real::new();
    let locks = real.repo_dir().join("locks");
    for round in 0..3 {
        fill(&mut real, round + 1, 8, 200_000);
        real.backup();
        assert!(!locks.exists(), "a backup made locks/");
    }
    real.repo.check(CheckScope::ReadData(100)).unwrap();
    assert!(!locks.exists(), "a check made locks/");
    // While it runs, too: a thread watches the folder during a backup.
    let watching = AtomicBool::new(true);
    let seen = AtomicBool::new(false);
    fill(&mut real, 9, 40, 400_000);
    thread::scope(|scope| {
        scope.spawn(|| {
            while watching.load(Ordering::SeqCst) {
                if locks.exists() {
                    seen.store(true, Ordering::SeqCst);
                }
                thread::sleep(Duration::from_millis(2));
            }
        });
        real.backup();
        watching.store(false, Ordering::SeqCst);
    });
    assert!(
        !seen.load(Ordering::SeqCst),
        "locks/ appeared during a backup"
    );
    let pin = real.repo.pin();
    let Planned::Ready(plan) = real.repo.plan_retention(&keep_one(), &pin).unwrap() else {
        panic!("the guards should pass");
    };
    let applied = real.repo.apply_retention(&plan).unwrap();
    assert!(matches!(applied, Retention::Applied { .. }));
    assert!(!locks.exists(), "a prune made locks/");
    assert!(
        files_under(&real.repo_dir())
            .iter()
            .all(|f| !f.starts_with(&locks)),
        "a file of a lock is in the repository"
    );
}

/// `check` with `ReadData(p)` reads a random part of the packs: damage in one pack out of
/// many is seen by `p` = 100 every time, by a `Structure` check never, and by a percentage
/// some of the times and not others.
#[test]
fn a_subset_check_finds_damage_by_chance_and_the_full_check_always() {
    let mut real = Real::new();
    for round in 0..12 {
        fill(&mut real, round + 1, 2, 150_000);
        real.backup();
    }
    let packs: Vec<_> = files_under(&real.repo_dir().join("data"));
    assert!(
        packs.len() >= 10,
        "{} packs: too few for the test",
        packs.len()
    );
    // The largest pack holds file data; a small one is a tree, and the middle of it is its header.
    let victim = packs
        .iter()
        .max_by_key(|p| fs::metadata(p).unwrap().len())
        .unwrap();
    let mut bytes = fs::read(victim).unwrap();
    let middle = bytes.len() / 4;
    bytes[middle] ^= 0xFF;
    fs::write(victim, bytes).unwrap();

    let structure = real.repo.check(CheckScope::Structure).unwrap();
    eprintln!(
        "STRUCTURE after damage in {}: {structure:?}",
        victim.display()
    );
    assert!(
        structure.is_clean(),
        "the structure does not read the data: {structure:?}"
    );
    for _ in 0..3 {
        assert!(
            !real
                .repo
                .check(CheckScope::ReadData(100))
                .unwrap()
                .is_clean(),
            "a full read missed the damage"
        );
    }
    let found = (0..40)
        .filter(|_| {
            !real
                .repo
                .check(CheckScope::ReadData(50))
                .unwrap()
                .is_clean()
        })
        .count();
    assert!(
        (1..40).contains(&found),
        "50% found the damage {found} times out of 40: it should be neither never nor always"
    );
}

#[test]
fn a_subset_outside_one_to_a_hundred_is_refused_before_the_library_is_asked() {
    let real = Real::new();
    for percent in [0_u8, 101, 255] {
        let refused = real.repo.check(CheckScope::ReadData(percent));
        assert!(refused.is_err(), "{percent} was accepted");
    }
}

#[test]
fn a_source_is_a_folder_and_nothing_else() {
    let mut real = Real::new();
    let file = real.dir.path().join("a-file");
    fs::write(&file, b"x").unwrap();
    let root = SourceRoot::new(file.to_str().unwrap()).unwrap();
    assert!(real.repo.backup(&BackupSpec::new(root)).is_err());
}
