//! The real repository passes the same suite as the fake, and keeps its own promises.

mod common;

use common::{PASSWORD, Real, password, repo_path};
use std::{fs, os::unix::fs::PermissionsExt, path::Path};
use sysdeck_backup_repo::{
    BackupSpec, Password, RepoError, RepoPath, Repository, RusticRepository, SourceRoot, TreePath,
    contract::{Harness, run_all},
};
use sysdeck_testutil::TempDir;

#[test]
fn the_real_repository_passes_the_contract() {
    run_all(Real::new);
}

#[test]
fn a_new_repository_is_private_and_marked() {
    let real = Real::new();
    let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&real.repo_dir()), 0o700);
    let marker = real.repo_dir().join("sysdeck-marker");
    assert_eq!(mode(&marker), 0o600);
    assert_eq!(
        fs::read_to_string(marker).unwrap(),
        real.repo.pin().id.as_str()
    );
}

#[test]
fn the_password_is_checked_and_a_second_key_opens() {
    let mut real = Real::new();
    let path = repo_path(real.dir.path());
    let wrong = Password::new("not the password".into()).unwrap();
    assert!(matches!(
        RusticRepository::open(&path, &wrong),
        Err(RepoError::WrongPassword)
    ));
    let recovery = Password::new("the recovery password".into()).unwrap();
    real.repo.add_key(&recovery).unwrap();
    let again = RusticRepository::open(&path, &recovery).unwrap();
    assert_eq!(again.pin(), real.repo.pin());
}

#[test]
fn a_repository_is_not_made_over_another_or_over_a_full_folder() {
    let real = Real::new();
    let path = repo_path(real.dir.path());
    assert!(matches!(
        RusticRepository::init(&path, &password()),
        Err(RepoError::AlreadyExists)
    ));
    let other = TempDir::new("backup-repo-full");
    fs::write(other.path().join("a-file"), b"x").unwrap();
    let full = RepoPath::new(other.path().to_str().unwrap()).unwrap();
    assert!(matches!(
        RusticRepository::init(&full, &password()),
        Err(RepoError::AlreadyExists)
    ));
}

#[test]
fn opening_what_is_not_a_repository_is_told_apart() {
    let dir = TempDir::new("backup-repo-none");
    let missing = repo_path(dir.path());
    assert!(matches!(
        RusticRepository::open(&missing, &password()),
        Err(RepoError::Unavailable)
    ));
    fs::create_dir(dir.path().join("repo")).unwrap();
    assert!(matches!(
        RusticRepository::open(&missing, &password()),
        Err(RepoError::NotARepository)
    ));
}

#[test]
fn a_colon_in_the_folder_name_is_not_a_backend() {
    let dir = TempDir::new("backup-repo-colon");
    let path = RepoPath::new(dir.path().join("rest:odd").to_str().unwrap()).unwrap();
    let repo = RusticRepository::init(&path, &password()).unwrap();
    assert_eq!(
        RusticRepository::open(&path, &password()).unwrap().pin(),
        repo.pin()
    );
}

#[test]
fn the_password_never_appears_in_the_repository_folder() {
    let mut real = Real::new();
    fs::write(real.source_dir().join("f"), b"data").unwrap();
    real.backup();
    for file in common::files_under(&real.repo_dir()) {
        let bytes = fs::read(&file).unwrap();
        assert!(
            !bytes
                .windows(PASSWORD.len())
                .any(|w| w == PASSWORD.as_bytes()),
            "{file:?}"
        );
    }
}

#[test]
fn a_source_that_is_a_file_or_missing_is_refused() {
    let mut real = Real::new();
    let file = real.dir.path().join("plain-file");
    fs::write(&file, b"x").unwrap();
    let root = SourceRoot::new(file.to_str().unwrap()).unwrap();
    let result = real.repo.backup(&BackupSpec::new(root));
    assert_eq!(
        result.map(|_| ()),
        Err(RepoError::InvalidInput("the source is not a folder"))
    );
    let snapshot = real.backup();
    let missing = TreePath::new("no/such").unwrap();
    assert_eq!(
        real.repo.list_dir(&snapshot.id, &missing).map(|_| ()),
        Err(RepoError::NotFound)
    );
}

#[test]
fn symlinks_are_listed_as_links_and_never_followed() {
    let mut real = Real::new();
    fs::write(real.source_dir().join("real"), b"secret").unwrap();
    std::os::unix::fs::symlink("/etc/passwd", real.source_dir().join("link")).unwrap();
    let info = real.backup();
    let listing = real
        .repo
        .list_dir(&info.id, &real.root().in_snapshot())
        .unwrap();
    let kinds: Vec<_> = listing
        .entries
        .iter()
        .map(|e| (e.name.as_str(), e.kind))
        .collect();
    use sysdeck_backup_repo::EntryKind::{File, Symlink};
    assert_eq!(kinds, [("link", Symlink), ("real", File)]);
    let link = real.root().in_snapshot().join("link").unwrap();
    assert_eq!(
        real.repo.read_file_at(&info.id, &link, 0, 10),
        Err(RepoError::NotFound)
    );
}

#[test]
fn a_snapshot_names_the_host_the_kernel_names() {
    let mut real = Real::new();
    let info = real.backup();
    let kernel = fs::read_to_string("/proc/sys/kernel/hostname").unwrap();
    assert_eq!(info.host, kernel.trim());
    assert_eq!(real.repo.snapshots().unwrap()[0].host, info.host);
}

#[test]
fn adopting_writes_the_marker_that_retention_needs() {
    use sysdeck_backup_repo::{KeepPolicy, Planned};
    let mut real = Real::new();
    real.backup();
    real.lose_marker();
    let pin = real.repo.pin();
    let policy = KeepPolicy::new(1, 0, 0, 0, 0).unwrap();
    assert!(matches!(
        real.repo.plan_retention(&policy, &pin).unwrap(),
        Planned::Skipped(_)
    ));
    real.repo.adopt().unwrap();
    assert!(matches!(
        real.repo.plan_retention(&policy, &pin).unwrap(),
        Planned::Ready(_)
    ));
}
