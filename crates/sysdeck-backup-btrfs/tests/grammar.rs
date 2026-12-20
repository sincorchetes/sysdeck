//! The commands are a closed grammar: what they are made of is checked, and nothing else is ever an
//! argument.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::path::Path;

use common::*;
use sysdeck_backup_btrfs::{Call, DIR, MOUNT_OPTIONS, TOP_OPTIONS, Tool};

fn args(call: &Call) -> Vec<&str> {
    call.args.iter().map(String::as_str).collect()
}

#[test]
fn each_command_is_what_it_says_and_nothing_more() {
    let top = Path::new("/run/m/t");
    let all = Call::list(top).unwrap();
    assert_eq!(all.tool, Tool::Btrfs);
    assert_eq!(
        args(&all),
        ["subvolume", "list", "-u", "-q", "-R", "/run/m/t"]
    );
    assert_eq!(
        args(&Call::show(top).unwrap()),
        ["subvolume", "show", "/run/m/t"]
    );
    assert_eq!(
        args(&Call::usage(top).unwrap()),
        ["filesystem", "usage", "-b", "/run/m/t"]
    );
    let made = Call::snapshot(
        Path::new("/run/m/t/@home"),
        Path::new("/run/m/t/.sysdeck-backup/x"),
    )
    .unwrap();
    assert_eq!(
        args(&made),
        [
            "subvolume",
            "snapshot",
            "-r",
            "/run/m/t/@home",
            "/run/m/t/.sysdeck-backup/x"
        ]
    );
    let gone = Call::delete(Path::new("/run/m/t/.sysdeck-backup/x")).unwrap();
    assert_eq!(
        args(&gone),
        ["subvolume", "delete", "/run/m/t/.sysdeck-backup/x"]
    );
    assert_eq!(
        (DIR, TOP_OPTIONS, MOUNT_OPTIONS),
        (
            ".sysdeck-backup",
            "subvolid=5,nosuid,nodev,noexec",
            "ro,nosuid,nodev,noexec"
        )
    );
}

#[test]
fn a_snapshot_is_read_only_and_a_delete_is_of_one_subvolume_only() {
    let made = Call::snapshot(Path::new("/a"), Path::new("/b")).unwrap();
    assert_eq!(made.args.iter().filter(|a| a.starts_with('-')).count(), 1);
    assert!(made.args.contains(&"-r".to_owned()));
    let gone = Call::delete(Path::new("/a")).unwrap();
    assert_eq!(gone.args, ["subvolume", "delete", "/a"]);
    assert!(
        !gone.args.iter().any(|a| a.starts_with('-')),
        "no option of a delete exists to be asked for"
    );
}

#[test]
fn the_top_level_and_a_snapshot_are_mounted_by_the_uuid_with_the_options_of_the_class() {
    let top = Call::mount_top(&fs(), Path::new("/run/m/00ab-top")).unwrap();
    assert_eq!(top.tool, Tool::Mount);
    assert_eq!(
        args(&top),
        [
            "-t",
            "btrfs",
            "-o",
            "subvolid=5,nosuid,nodev,noexec",
            &format!("UUID={FS}"),
            "/run/m/00ab-top"
        ]
    );
    let snap = Call::mount_snapshot(&fs(), 258, Path::new("/run/m/00ab")).unwrap();
    assert_eq!(
        args(&snap),
        [
            "-t",
            "btrfs",
            "-o",
            "ro,nosuid,nodev,noexec,subvolid=258",
            &format!("UUID={FS}"),
            "/run/m/00ab"
        ]
    );
    let un = Call::unmount(Path::new("/run/m/00ab")).unwrap();
    assert_eq!((un.tool, args(&un)), (Tool::Umount, vec!["/run/m/00ab"]));
}

#[test]
fn a_place_that_is_not_an_absolute_plain_path_is_never_an_argument() {
    for bad in [
        "", "x", "-x", "./x", "/a/../b", "/..", "/a\nb", "/a\0b", "/a\tb", "run/x",
    ] {
        let at = Path::new(bad);
        assert!(Call::list(at).is_err(), "{bad:?}");
        assert!(Call::show(at).is_err(), "{bad:?}");
        assert!(Call::usage(at).is_err(), "{bad:?}");
        assert!(Call::delete(at).is_err(), "{bad:?}");
        assert!(Call::unmount(at).is_err(), "{bad:?}");
        assert!(Call::mount_top(&fs(), at).is_err(), "{bad:?}");
        assert!(Call::mount_snapshot(&fs(), 1, at).is_err(), "{bad:?}");
        assert!(Call::snapshot(at, Path::new("/ok")).is_err(), "{bad:?}");
        assert!(Call::snapshot(Path::new("/ok"), at).is_err(), "{bad:?}");
    }
    // A level that merely begins with a dot is a plain path; the grammar of a subvolume is what
    // keeps `.sysdeck-backup` from being a source.
    assert!(Call::list(Path::new("/a/.b/c")).is_ok());
}

#[test]
fn the_file_system_of_a_top_level_is_asked_with_show() {
    let call = Call::fs_show(Path::new("/run/m/t")).unwrap();
    assert_eq!(
        (call.tool, args(&call)),
        (Tool::Btrfs, vec!["filesystem", "show", "/run/m/t"])
    );
    assert!(Call::fs_show(Path::new("t")).is_err());
}

#[test]
fn the_disks_of_a_file_system_are_asked_with_its_uuid_and_nothing_else() {
    let call = Call::fs_devices(&fs());
    assert_eq!(
        (call.tool, args(&call)),
        (Tool::Btrfs, vec!["filesystem", "show", FS])
    );
}
