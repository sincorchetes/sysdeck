//! Cross-check with the `restic` program, only if it is on the `PATH`: it lists, checks and
//! reads what this crate wrote, and this crate opens what restic wrote. Skipped cleanly if not.

mod common;

use common::{PASSWORD, Real, password, repo_path};
use std::{fs, path::Path, process::Command};
use sysdeck_backup_repo::{
    CheckScope, Repository, RusticRepository, SourceRoot, contract::Harness,
};
use sysdeck_testutil::TempDir;

fn restic(args: &[&str], repo: &Path, cache: &Path) -> std::process::Output {
    Command::new("restic")
        .args(args)
        .arg("--repo")
        .arg(repo)
        .env("RESTIC_PASSWORD", PASSWORD)
        .env("RESTIC_CACHE_DIR", cache)
        .output()
        .unwrap()
}

fn available() -> bool {
    Command::new("restic")
        .arg("version")
        .output()
        .is_ok_and(|o| o.status.success())
}

#[test]
fn restic_reads_what_we_wrote() {
    if !available() {
        eprintln!("restic is not on the PATH: skipped");
        return;
    }
    let mut real = Real::new();
    real.put(&[("a.txt", b"hello"), ("d/b.txt", b"world")]);
    real.backup();
    let cache = real.dir.path().join("cache");
    let snapshots = restic(&["snapshots", "--json"], &real.repo_dir(), &cache);
    assert!(snapshots.status.success());
    assert!(String::from_utf8_lossy(&snapshots.stdout).contains("\"hostname\""));
    let check = restic(&["check", "--read-data"], &real.repo_dir(), &cache);
    assert!(
        check.status.success(),
        "{}",
        String::from_utf8_lossy(&check.stderr)
    );
}

#[test]
fn we_read_what_restic_wrote() {
    if !available() {
        eprintln!("restic is not on the PATH: skipped");
        return;
    }
    let dir = TempDir::new("backup-repo-restic");
    let (source, repo, cache) = (
        dir.path().join("src"),
        dir.path().join("repo"),
        dir.path().join("cache"),
    );
    fs::create_dir(&source).unwrap();
    fs::write(source.join("from-restic"), b"data").unwrap();
    assert!(restic(&["init"], &repo, &cache).status.success());
    let source_arg = source.to_str().unwrap();
    assert!(
        restic(&["backup", source_arg], &repo, &cache)
            .status
            .success()
    );

    let opened = RusticRepository::open(&repo_path(dir.path()), &password()).unwrap();
    let all = opened.snapshots().unwrap();
    assert_eq!(all.len(), 1);
    let root = SourceRoot::new(source_arg).unwrap();
    let listing = opened.list_dir(&all[0].id, &root.in_snapshot()).unwrap();
    assert_eq!(listing.entries[0].name, "from-restic");
    assert!(
        opened
            .check(CheckScope::read_data(100).unwrap())
            .unwrap()
            .is_clean()
    );
}
