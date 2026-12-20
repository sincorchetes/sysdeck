#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};

use sysdeck_backup_btrfs::{Host, MOST_OUTPUT};
use sysdeck_backup_btrfs_run::RealHost;
use sysdeck_testutil::TempDir;

fn me() -> u32 {
    fs::metadata("/proc/self").unwrap().uid()
}

fn mode(path: &std::path::Path) -> u32 {
    fs::symlink_metadata(path).unwrap().mode() & 0o7777
}

#[test]
fn our_folder_is_made_private_and_is_taken_again_only_if_it_is_still_so() {
    let dir = TempDir::new("host-folder");
    let at = dir.path().join(".sysdeck-backup");
    let mut host = RealHost::reading(&dir.path().join("table"), me());
    assert_eq!(host.private_folder(&at), Ok(()));
    assert_eq!(mode(&at), 0o700);
    assert_eq!(
        host.private_folder(&at),
        Ok(()),
        "the second time it is there and is ours"
    );
}

#[test]
fn a_folder_that_is_there_and_is_not_ours_is_never_adopted() {
    let dir = TempDir::new("host-adopt");
    let mut host = RealHost::reading(&dir.path().join("table"), me());
    for (name, mode_bits) in [
        ("open", 0o755),
        ("group", 0o770),
        ("tight", 0o500),
        ("sticky", 0o1700),
    ] {
        let at = dir.path().join(name);
        fs::create_dir(&at).unwrap();
        fs::set_permissions(&at, fs::Permissions::from_mode(mode_bits)).unwrap();
        assert!(host.private_folder(&at).is_err(), "{name}: {mode_bits:o}");
        assert_eq!(mode(&at), mode_bits, "{name}: it was not changed");
    }
    let file = dir.path().join("file");
    fs::write(&file, "x").unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(
        host.private_folder(&file).is_err(),
        "a file is not a folder"
    );
    let real = dir.path().join("real");
    fs::create_dir(&real).unwrap();
    fs::set_permissions(&real, fs::Permissions::from_mode(0o700)).unwrap();
    let link = dir.path().join("link");
    symlink(&real, &link).unwrap();
    assert!(
        host.private_folder(&link).is_err(),
        "a link is not followed"
    );
    let other = RealHost::reading(&dir.path().join("table"), me().wrapping_add(1));
    let mut other = other;
    assert!(
        other.private_folder(&real).is_err(),
        "a folder of another owner"
    );
    let mut gone = RealHost::reading(&dir.path().join("table"), me());
    assert!(
        gone.private_folder(&dir.path().join("none/deeper"))
            .is_err(),
        "no parent to make it in"
    );
}

#[test]
fn the_table_is_read_bounded_and_lossily() {
    let dir = TempDir::new("host-table");
    let table = dir.path().join("table");
    fs::write(&table, "36 29 0:30 / /run rw - tmpfs tmpfs rw\n").unwrap();
    let mut host = RealHost::reading(&table, me());
    assert_eq!(
        host.mountinfo().unwrap(),
        "36 29 0:30 / /run rw - tmpfs tmpfs rw\n"
    );
    fs::write(&table, b"a \xff b\n").unwrap();
    assert_eq!(host.mountinfo().unwrap(), "a \u{fffd} b\n");
    fs::write(&table, vec![b'x'; MOST_OUTPUT]).unwrap();
    assert_eq!(host.mountinfo().unwrap().len(), MOST_OUTPUT);
    fs::write(&table, vec![b'x'; MOST_OUTPUT + 1]).unwrap();
    assert!(
        host.mountinfo().is_err(),
        "a table that is longer is not a short one"
    );
    let mut missing = RealHost::reading(&dir.path().join("none"), me());
    assert!(missing.mountinfo().is_err());
}

#[test]
fn the_real_table_is_the_one_of_the_process() {
    let mut host = RealHost::new();
    let table = host.mountinfo().unwrap();
    assert!(
        table.lines().any(|l| l.contains(" - ")),
        "{}",
        &table[..table.len().min(80)]
    );
}
