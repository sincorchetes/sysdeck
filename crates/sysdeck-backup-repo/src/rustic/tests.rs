//! What only the library's own types can show.

use super::*;
use crate::{BackupSpec, SourceRoot};
use sysdeck_testutil::TempDir;

#[test]
fn a_snapshot_records_our_command_and_not_our_argv() {
    let dir = TempDir::new("backup-repo-unit");
    let source = dir.path().join("src");
    fs::create_dir(&source).unwrap();
    fs::write(source.join("f"), b"x").unwrap();
    let path = RepoPath::new(dir.path().join("repo").to_str().unwrap()).unwrap();
    let password = Password::new("a unit test password".into()).unwrap();
    let mut repo = RusticRepository::init(&path, &password).unwrap();
    let root = SourceRoot::new(source.to_str().unwrap()).unwrap();
    repo.backup(&BackupSpec::new(root)).unwrap();

    let snapshots = repo.open_now().unwrap().get_all_snapshots().unwrap();
    assert_eq!(snapshots.len(), 1);
    let summary = snapshots[0].summary.as_ref().unwrap();
    assert_eq!(summary.command, "sysdeck-backup");
}

#[test]
fn the_cache_is_off_and_no_file_is_read() {
    let options = options();
    assert!(options.no_cache);
    assert!(options.cache_dir.is_none());
    assert!(options.warm_up_command.is_none() && options.warm_up_wait_command.is_none());
}
