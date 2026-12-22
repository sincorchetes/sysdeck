#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::path::Path;

use sysdeck_backup_capture::{Paths, Unready, open_repository};
use sysdeck_backup_repo::{Password, RepoPath, RusticRepository};
use sysdeck_testutil::TempDir;

const KEY: &str = "a key for the tests, not a real one";

struct Fixture {
    dir: TempDir,
    paths: Paths,
}

fn fixture() -> Fixture {
    let dir = TempDir::new("capture-paths");
    let repo = dir.path().join("repo");
    let folder = RepoPath::new(repo.to_str().unwrap()).unwrap();
    RusticRepository::init(&folder, &Password::new(KEY.into()).unwrap()).unwrap();
    let paths = Paths {
        repository: dir.path().join("repository"),
        pin: dir.path().join("pin"),
        recovery: dir.path().join("recovery"),
        key: dir.path().join("repokey"),
        volumes: dir.path().join("volumes"),
        exclude: dir.path().join("exclude"),
        restore_root: dir.path().join("restore"),
        mount_root: dir.path().join("mnt"),
    };
    fs::write(&paths.repository, format!("{}\n", repo.display())).unwrap();
    fs::write(&paths.key, format!("{KEY}\n")).unwrap();
    Fixture { dir, paths }
}

#[test]
fn the_repository_is_opened_with_the_folder_and_the_key_of_the_files() {
    let f = fixture();
    assert!(open_repository(&f.paths).is_ok());
    fs::write(&f.paths.key, KEY).unwrap();
    assert!(
        open_repository(&f.paths).is_ok(),
        "the end of line is optional"
    );
}

#[test]
fn a_file_that_is_missing_empty_or_too_long_is_told_apart() {
    let f = fixture();
    let bad = |what: &Path, text: &[u8], wanted: Unready| {
        let before = fs::read(what).unwrap();
        fs::write(what, text).unwrap();
        assert_eq!(open_repository(&f.paths).err(), Some(wanted));
        fs::write(what, before).unwrap();
    };
    bad(&f.paths.repository, b"", Unready::Repository);
    bad(&f.paths.repository, b"relative/path\n", Unready::Repository);
    bad(&f.paths.repository, &[b'/'; 5000], Unready::Repository);
    bad(&f.paths.key, b"", Unready::Key);
    bad(&f.paths.key, &[b'k'; 5000], Unready::Key);
    bad(&f.paths.key, b"the wrong key\n", Unready::Open);
    fs::remove_file(&f.paths.key).unwrap();
    assert_eq!(open_repository(&f.paths).err(), Some(Unready::Key));
    fs::remove_file(&f.paths.repository).unwrap();
    assert_eq!(open_repository(&f.paths).err(), Some(Unready::Repository));
    drop(f.dir);
}

#[test]
fn the_system_paths_are_roots_files_and_the_credential_of_the_unit() {
    let paths = Paths::system(Path::new("/run/credentials/unit"));
    assert_eq!(paths.key, Path::new("/run/credentials/unit/repokey"));
    assert_eq!(paths.pin, Path::new("/etc/sysdeck/backup-repository-pin"));
    // The service of the backups reads the time of this file as the start of a maintenance that never ran.
    assert_eq!(
        paths.pin,
        Path::new(sysdeck_backup_state::REPOSITORY_PIN_FILE)
    );
    assert_eq!(
        paths.recovery,
        Path::new("/etc/sysdeck/backup-recovery-confirmed")
    );
    assert_eq!(
        paths.repository,
        Path::new("/etc/sysdeck/backup-repository")
    );
    assert_eq!(paths.volumes, Path::new("/etc/sysdeck/backup-volumes"));
    assert_eq!(paths.mount_root, Path::new("/run/sysdeck-backup-mnt"));
}
