//! The real machine: what a descriptor says of a path, and what `/proc` and `/sys` say of devices.

use std::fs;
use std::os::unix::fs::{FileTypeExt, symlink};

use sysdeck_backup_guest_run::{Dev, Host, Kind, RealHost};
use sysdeck_testutil::TempDir;

#[test]
fn a_file_is_known_by_the_file_system_that_holds_it() {
    let dir = TempDir::new("guest-run-real");
    let (a, b) = (dir.path().join("a.img"), dir.path().join("b.img"));
    fs::write(&a, b"x").unwrap();
    fs::write(&b, b"y").unwrap();
    let (first, second) = (
        RealHost.identify(a.to_str().unwrap()).unwrap(),
        RealHost.identify(b.to_str().unwrap()).unwrap(),
    );
    assert_eq!(first.kind, Kind::Regular);
    assert_eq!(first.dev, second.dev);
    assert_eq!(first.rdev, Dev::new(0, 0));
}

#[test]
fn a_link_is_followed_to_what_it_leads_to() {
    let dir = TempDir::new("guest-run-real");
    let target = dir.path().join("t.img");
    fs::write(&target, b"x").unwrap();
    symlink(&target, dir.path().join("link")).unwrap();
    symlink(dir.path(), dir.path().join("to-dir")).unwrap();
    symlink(dir.path().join("nowhere"), dir.path().join("dangling")).unwrap();
    let through = RealHost
        .identify(dir.path().join("link").to_str().unwrap())
        .unwrap();
    let direct = RealHost.identify(target.to_str().unwrap()).unwrap();
    assert_eq!(through, direct);
    let directory = RealHost
        .identify(dir.path().join("to-dir").to_str().unwrap())
        .unwrap();
    assert_eq!(directory.kind, Kind::Other);
    assert!(
        RealHost
            .identify(dir.path().join("dangling").to_str().unwrap())
            .is_err()
    );
}

#[test]
fn what_is_not_there_or_is_not_a_file_or_a_block_device_says_so() {
    assert!(RealHost.identify("/nonexistent/nowhere.img").is_err());
    assert_eq!(RealHost.identify("/dev/null").unwrap().kind, Kind::Other);
    assert_eq!(RealHost.identify("/").unwrap().kind, Kind::Other);
}

#[test]
fn a_block_device_is_known_by_its_own_number() {
    let Some(node) = fs::read_dir("/dev")
        .unwrap()
        .filter_map(Result::ok)
        .find(|entry| entry.file_type().is_ok_and(|kind| kind.is_block_device()))
    else {
        eprintln!("skipping: this machine shows no block device in /dev");
        return;
    };
    let identity = RealHost.identify(node.path().to_str().unwrap()).unwrap();
    assert_eq!(identity.kind, Kind::Block);
    assert_ne!(identity.rdev, Dev::new(0, 0));
    // What it is made of can be read, whatever it is: nothing for a disk, something for a mapping.
    assert!(RealHost.slaves(identity.rdev).is_ok());
}

#[test]
fn the_mount_table_is_read_and_has_the_root() {
    let table = RealHost.mountinfo().unwrap();
    assert!(table.lines().any(|line| line.contains(" / ")));
    assert!(table.lines().count() > 1);
}

#[test]
fn a_device_that_is_not_there_has_no_make_up_to_read() {
    assert!(RealHost.slaves(Dev::new(0, 0)).is_err());
    assert!(
        RealHost
            .slaves(Dev::new(4_000_000_000, 4_000_000_000))
            .is_err()
    );
}
