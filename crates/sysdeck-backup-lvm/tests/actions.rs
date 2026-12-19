#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use sysdeck_backup_snap::*;

#[test]
fn a_classic_snapshot_is_made_read_only_tagged_and_of_the_size_asked() {
    let bench = bench_with(&(origin_row() + &snap_row(7, "sysdeck_backup")));
    let plan = Plan {
        origin: pin(),
        name: SnapshotName::parse(SNAP).unwrap(),
        size: Some(2_147_483_648),
    };
    let made = bench.runner().create(&plan).unwrap();
    assert_eq!((made.uuid, made.vg.as_str()), (uuid(7), "vg0"));
    assert_eq!(
        bench.log()[0],
        format!("lvcreate -s -pr -n {SNAP} --addtag sysdeck_backup -L 2147483648b vg0/data")
    );
}

#[test]
fn a_thin_snapshot_has_no_size() {
    let bench = bench_with(&(origin_row() + &snap_row(7, "sysdeck_backup")));
    let plan = Plan {
        origin: pin(),
        name: SnapshotName::parse(SNAP).unwrap(),
        size: None,
    };
    bench.runner().create(&plan).unwrap();
    assert_eq!(
        bench.log()[0],
        format!("lvcreate -s -pr -n {SNAP} --addtag sysdeck_backup vg0/data")
    );
}

#[test]
fn a_snapshot_that_is_not_what_was_asked_for_is_an_error() {
    let plan = Plan {
        origin: pin(),
        name: SnapshotName::parse(SNAP).unwrap(),
        size: Some(1),
    };
    let bench = bench_with(&(origin_row() + &snap_row(7, "other")));
    assert_eq!(
        bench.runner().create(&plan),
        Err(RunnerError::Failed),
        "no tag"
    );
    let elsewhere = row(SNAP, 7, "sri-a-s---", "other", "", NO, "sysdeck_backup");
    bench.program("lvs", &elsewhere, 0);
    assert_eq!(
        bench.runner().create(&plan),
        Err(RunnerError::Failed),
        "another origin"
    );
    bench.program("lvs", &origin_row(), 0);
    assert_eq!(
        bench.runner().create(&plan),
        Err(RunnerError::Failed),
        "not there after all"
    );
    bench.program("lvcreate", "", 5);
    assert_eq!(bench.runner().create(&plan), Err(RunnerError::Failed));
}

#[test]
fn a_thin_snapshot_is_activated_with_the_flag_that_skip_activation_needs() {
    let bench = bench_with(&snap_row(7, "sysdeck_backup"));
    bench.runner().activate(&snap(7)).unwrap();
    assert_eq!(
        bench.log().last().unwrap(),
        &format!("lvchange -ay -K vg0/{SNAP}")
    );
    bench.program("lvchange", "", 5);
    assert_eq!(bench.runner().activate(&snap(7)), Err(RunnerError::Failed));
}

#[test]
fn nothing_is_done_to_a_volume_that_is_not_our_snapshot_any_more() {
    let bench = bench_with(&snap_row(7, "other"));
    let mut runner = bench.runner();
    let at = bench.mount_root().join("00000000000000ab");
    assert_eq!(
        runner.activate(&snap(7)),
        Err(RunnerError::Failed),
        "no tag"
    );
    assert_eq!(runner.mount(&snap(7), &at, "ro"), Err(RunnerError::Failed));
    assert_eq!(runner.remove(&snap(7)), Err(RunnerError::Failed));
    assert_eq!(runner.usage(&snap(7)), Err(RunnerError::Failed));
    bench.program("lvs", &snap_row(8, "sysdeck_backup"), 0);
    assert_eq!(
        runner.activate(&snap(7)),
        Err(RunnerError::Gone),
        "another uuid"
    );
    assert_eq!(runner.mount(&snap(7), &at, "ro"), Err(RunnerError::Gone));
    assert_eq!(runner.remove(&snap(7)), Err(RunnerError::Gone));
    bench.program("lvs", "", 0);
    assert_eq!(runner.remove(&snap(7)), Err(RunnerError::Gone), "not there");
    let touched = bench
        .log()
        .iter()
        .any(|l| l.starts_with("lvchange") || l.starts_with("lvremove") || l.starts_with("mount"));
    assert!(!touched, "{:?}", bench.log());
}

#[test]
fn a_snapshot_is_mounted_read_only_under_the_root_of_the_runs_and_nowhere_else() {
    let bench = bench_with(&snap_row(7, "sysdeck_backup"));
    bench.program("blkid", "xfs\n", 0);
    let mut runner = bench.runner();
    let at = bench.mount_root().join("00000000000000ab");
    runner
        .mount(&snap(7), &at, mount_options(FsKind::Xfs))
        .unwrap();
    assert_eq!(
        bench.log().last().unwrap(),
        &format!(
            "mount -t xfs -o ro,nouuid,norecovery,nosuid,nodev,noexec {DEV_SNAP} {}",
            at.display()
        )
    );
    let mode =
        std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(&at).unwrap().permissions());
    assert_eq!(mode & 0o777, 0o700);
    assert_eq!(
        runner.mount(&snap(7), &at, "ro"),
        Err(RunnerError::Busy),
        "the folder is there"
    );
    for outside in [
        bench.dir.path().join("elsewhere"),
        bench.mount_root().join("a").join("b"),
        "/".into(),
    ] {
        assert_eq!(
            runner.mount(&snap(7), &outside, "ro"),
            Err(RunnerError::Failed),
            "{outside:?}"
        );
    }
    let before = bench.log().len();
    let other = bench.mount_root().join("00000000000000cd");
    bench.program("mount", "", 32);
    assert_eq!(
        runner.mount(&snap(7), &other, "ro"),
        Err(RunnerError::Failed)
    );
    assert!(bench.log().len() > before && bench.log().last().unwrap().starts_with("mount"));
    bench.program("blkid", "btrfs\n", 0);
    let third = bench.mount_root().join("00000000000000ef");
    assert_eq!(
        runner.mount(&snap(7), &third, "ro"),
        Err(RunnerError::Failed)
    );
    assert!(
        !third.exists(),
        "no folder is made for a file system we do not mount"
    );
}

#[test]
fn what_is_not_mounted_is_gone_and_its_folder_goes_with_it() {
    let bench = Bench::new();
    let mut runner = bench.runner();
    let at = bench.mount_root().join("00000000000000ab");
    std::fs::create_dir(&at).unwrap();
    assert_eq!(runner.unmount(&at), Err(RunnerError::Gone));
    assert!(!at.exists());
    assert!(bench.log().iter().all(|l| !l.starts_with("umount")));
}

#[test]
fn a_mount_is_unmounted_plainly_and_a_busy_one_is_busy() {
    let bench = Bench::new();
    let at = bench.mount_root().join("00000000000000ab");
    std::fs::create_dir(&at).unwrap();
    bench.mountinfo(&format!(
        "1 2 3:4 / {} ro - xfs {DEV_SNAP} ro\n",
        at.display()
    ));
    let mut runner = bench.runner();
    runner.unmount(&at).unwrap();
    assert_eq!(
        bench.log().last().unwrap(),
        &format!("umount {}", at.display())
    );
    bench.program("umount", "", 32);
    std::fs::create_dir_all(&at).unwrap();
    assert_eq!(runner.unmount(&at), Err(RunnerError::Busy));
    assert!(at.exists(), "a folder with a mount in it is not removed");
    assert_eq!(
        runner.unmount(&bench.dir.path().join("x")),
        Err(RunnerError::Failed)
    );
}

#[test]
fn a_mounted_snapshot_is_not_removed_and_a_free_one_is_removed_by_name_only() {
    let bench = bench_with(&snap_row(7, "sysdeck_backup"));
    bench.mountinfo(&format!("1 2 3:4 / /somewhere ro - xfs {DEV_SNAP} ro\n"));
    let mut runner = bench.runner();
    assert_eq!(runner.remove(&snap(7)), Err(RunnerError::Busy));
    assert!(bench.log().iter().all(|l| !l.starts_with("lvremove")));
    bench.mountinfo("1 2 3:4 / /somewhere ro - xfs /dev/mapper/vg0-data ro\n");
    // Said removed with status 0 and still there, as `lvremove` does without `CAP_SYS_ADMIN`.
    assert_eq!(runner.remove(&snap(7)), Err(RunnerError::Failed));
    // Gone from the metadata, and its device-mapper node still there: the same lie, another form.
    bench.lvremove_removes();
    let stale = bench
        .dm_dir()
        .join("vg0-sysdeck--bak--20270115T080000Z--00000000000000ab");
    std::fs::write(&stale, "").unwrap();
    assert_eq!(runner.remove(&snap(7)), Err(RunnerError::Failed));
    bench.program("lvs", &snap_row(7, "sysdeck_backup"), 0);
    std::fs::remove_file(&stale).unwrap();
    bench.lvremove_removes();
    runner.remove(&snap(7)).unwrap();
    assert_eq!(
        bench
            .log()
            .iter()
            .rfind(|l| l.starts_with("lvremove"))
            .unwrap(),
        &format!("lvremove -f vg0/{SNAP}")
    );
    bench.program("lvremove", "", 5);
    bench.program("lvs", &snap_row(7, "sysdeck_backup"), 0);
    assert_eq!(runner.remove(&snap(7)), Err(RunnerError::Failed));
}
