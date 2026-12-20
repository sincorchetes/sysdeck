//! The commands as a closed grammar: what they are, and what can never be in them.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::Path;

use sysdeck_backup_snap::{RunId, SnapshotName, ZfsName};
use sysdeck_backup_zfs::{Call, HOLD_TAG, MARKER, MOUNT_OPTIONS, Snapshot, Tool};

const RUN: u64 = 0xab;

fn dataset() -> ZfsName {
    ZfsName::new("tank/home").unwrap()
}

fn snapshot() -> Snapshot {
    Snapshot::new(
        dataset(),
        SnapshotName::new(1_800_000_000, RunId::new(RUN)).unwrap(),
    )
}

const SNAP: &str = "tank/home@sysdeck-bak-20270115T080000Z-00000000000000ab";

#[test]
fn each_command_is_what_it_is_and_nothing_else() {
    let zfs = |args: &[&str]| Call {
        tool: Tool::Zfs,
        args: args.iter().map(ToString::to_string).collect(),
    };
    assert_eq!(
        Call::inspect(&dataset()),
        zfs(&[
            "get",
            "-H",
            "-p",
            "-o",
            "property,value",
            "type,guid,available,canmount,encryption,keystatus",
            "tank/home"
        ])
    );
    assert_eq!(
        Call::create(&snapshot(), RunId::new(RUN)),
        zfs(&[
            "snapshot",
            "-o",
            "org.sysdeck:backup=00000000000000ab",
            SNAP
        ])
    );
    assert_eq!(
        Call::hold(&snapshot()),
        zfs(&["hold", "sysdeck-backup", SNAP])
    );
    assert_eq!(
        Call::release(&snapshot()),
        zfs(&["release", "sysdeck-backup", SNAP])
    );
    assert_eq!(Call::holds(&snapshot()), zfs(&["holds", "-H", "-p", SNAP]));
    assert_eq!(Call::destroy(&snapshot()), zfs(&["destroy", SNAP]));
    assert_eq!(
        Call::ours(&dataset()),
        zfs(&[
            "list",
            "-H",
            "-p",
            "-t",
            "snapshot",
            "-d",
            "1",
            "-o",
            "name,guid,org.sysdeck:backup",
            "tank/home"
        ])
    );
}

#[test]
fn a_snapshot_is_mounted_read_only_with_nothing_that_runs_or_makes_a_device() {
    let call = Call::mount(
        &snapshot(),
        Path::new("/run/sysdeck-backup/00000000000000ab"),
    )
    .unwrap();
    assert_eq!(call.tool, Tool::Mount);
    assert_eq!(
        call.args,
        [
            "-t",
            "zfs",
            "-o",
            "ro,nosuid,nodev,noexec",
            SNAP,
            "/run/sysdeck-backup/00000000000000ab"
        ]
    );
    assert_eq!(MOUNT_OPTIONS, "ro,nosuid,nodev,noexec");
    let off = Call::unmount(Path::new("/run/sysdeck-backup/00000000000000ab")).unwrap();
    assert_eq!(
        (off.tool, off.args),
        (
            Tool::Umount,
            vec!["/run/sysdeck-backup/00000000000000ab".to_owned()]
        )
    );
}

#[test]
fn a_place_that_is_not_an_absolute_plain_path_is_not_mounted() {
    for bad in [
        "relative",
        "",
        "-o",
        "/run/../etc",
        "/run/a\nb",
        "/run/\u{1b}[0m",
        "run/x",
    ] {
        assert!(Call::mount(&snapshot(), Path::new(bad)).is_err(), "{bad:?}");
        assert!(Call::unmount(Path::new(bad)).is_err(), "{bad:?}");
    }
}

#[test]
fn destroy_is_one_snapshot_and_never_a_dataset_or_a_family_or_forced() {
    let call = Call::destroy(&snapshot());
    assert_eq!(call.args.len(), 2);
    assert!(
        call.args[1].contains('@'),
        "a destroy without a snapshot would destroy the dataset"
    );
    for flag in ["-r", "-R", "-f", "-F", "-d", "-p", "-n"] {
        assert!(!call.args.iter().any(|a| a == flag), "{flag}");
    }
}

#[test]
fn nothing_but_the_fixed_words_begins_with_a_dash_and_nothing_recursive_is_asked() {
    let calls = [
        Call::inspect(&dataset()),
        Call::create(&snapshot(), RunId::new(RUN)),
        Call::hold(&snapshot()),
        Call::release(&snapshot()),
        Call::holds(&snapshot()),
        Call::destroy(&snapshot()),
        Call::ours(&dataset()),
        Call::mount(&snapshot(), Path::new("/run/x")).unwrap(),
        Call::unmount(Path::new("/run/x")).unwrap(),
    ];
    let fixed = ["-H", "-p", "-o", "-t", "-d", "-t", "-d"];
    for call in &calls {
        for arg in call.args.iter().filter(|a| a.starts_with('-')) {
            assert!(fixed.contains(&arg.as_str()), "{call:?}: {arg}");
        }
        for arg in &call.args {
            assert!(
                !["-r", "-R", "-f", "-F"].contains(&arg.as_str()),
                "{call:?}"
            );
        }
    }
    assert_eq!(MARKER, "org.sysdeck:backup");
    assert_eq!(HOLD_TAG, "sysdeck-backup");
}

#[test]
fn a_snapshot_is_written_and_read_back_in_its_exact_shape_only() {
    assert_eq!(snapshot().to_string(), SNAP);
    assert_eq!(Snapshot::parse(SNAP).unwrap(), snapshot());
    assert_eq!(snapshot().run(), RunId::new(RUN));
    assert_eq!(snapshot().dataset(), &dataset());
    for bad in [
        "",
        "tank/home",
        "tank/home@",
        "tank/home@daily",
        "tank/home@sysdeck-bak-x",
        "tank/home@sysdeck-bak-20270115T080000Z-00000000000000AB",
        "@sysdeck-bak-20270115T080000Z-00000000000000ab",
        "tank/home#bm",
        "tank/ho me@sysdeck-bak-20270115T080000Z-00000000000000ab",
    ] {
        assert!(Snapshot::parse(bad).is_err(), "{bad:?}");
    }
}
