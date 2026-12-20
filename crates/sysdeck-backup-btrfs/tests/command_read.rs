//! The runner reads: a subvolume, what is inside it, the snapshots of ours and the mounts of the runs.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::path::{Path, PathBuf};

use common::*;
use sysdeck_backup_btrfs::{BtrfsRunner, Call, CommandRunner, ExecError, FakeExec, FakeHost};
use sysdeck_backup_snap::RunnerError;

// --- inspect --------------------------------------------------------------------------------------

#[test]
fn a_subvolume_is_read_with_its_room_what_is_inside_it_and_the_state_of_its_file_system() {
    let exec = with_fs()
        .expect(Call::list(&top()).unwrap(), ok(&list_home()))
        .expect(Call::show(&on_top("@home")).unwrap(), ok(SHOW_HOME))
        .expect(Call::usage(&top()).unwrap(), ok(USAGE));
    let sub = "61 60 0:56 /@home/docker /home/docker rw - btrfs /dev/vdb rw\n";
    let mut runner = runner(exec, &table(sub));
    let found = runner.inspect(&top(), &fs(), &path("@home")).unwrap();
    assert_eq!((found.id, &found.uuid), (256, &uuid(HOME)));
    assert!(found.writable);
    assert_eq!(
        found.nested, 2,
        "@home/nested and what is inside it, and not @homework"
    );
    assert_eq!(found.mounted_inside, 1);
    assert_eq!(
        (found.missing, found.free, found.unallocated),
        (0, 474_808_320, 815_398_912)
    );
    assert_eq!(found.metadata_free, 53_673_984 - 212_992);
    done(runner);
}

#[test]
fn a_file_system_mounted_read_only_is_said_not_to_be_writable() {
    let exec = with_fs()
        .expect(Call::list(&top()).unwrap(), ok(&list_home()))
        .expect(Call::show(&on_top("@home")).unwrap(), ok(SHOW_HOME))
        .expect(Call::usage(&top()).unwrap(), ok(USAGE));
    let ro = table("").replace(
        "0:54 / /run/sysdeck-backup-mnt/00000000000000ab-top rw,",
        "0:54 / /run/sysdeck-backup-mnt/00000000000000ab-top ro,",
    );
    let mut runner = runner(exec, &ro);
    assert!(
        !runner
            .inspect(&top(), &fs(), &path("@home"))
            .unwrap()
            .writable
    );
    done(runner);
}

#[test]
fn what_is_not_a_subvolume_is_gone_and_a_read_that_does_not_agree_is_a_failure() {
    let exec = with_fs().expect(Call::list(&top()).unwrap(), ok(&list_home()));
    let mut r = runner(exec, &table(""));
    assert_eq!(
        r.inspect(&top(), &fs(), &path("plain")),
        Err(RunnerError::Gone)
    );
    done(r);
    // `show` says another UUID or another id than the listing: it is not read as either.
    for text in [
        SHOW_HOME.replace(HOME, NESTED),
        SHOW_HOME.replace("Subvolume ID:           256", "Subvolume ID:           999"),
        "not a show".to_owned(),
    ] {
        let exec = with_fs()
            .expect(Call::list(&top()).unwrap(), ok(&list_home()))
            .expect(Call::show(&on_top("@home")).unwrap(), ok(&text));
        let mut r = runner(exec, &table(""));
        assert_eq!(
            r.inspect(&top(), &fs(), &path("@home")),
            Err(RunnerError::Failed)
        );
        done(r);
    }
}

#[test]
fn a_top_level_that_is_not_mounted_or_a_table_that_cannot_be_read_stops_before_the_listing() {
    let mut r = runner(with_fs(), "");
    assert_eq!(
        r.inspect(&top(), &fs(), &path("@home")),
        Err(RunnerError::Failed)
    );
    let (exec, _) = r.into_parts();
    assert_eq!(
        exec.seen,
        [Call::fs_show(&top()).unwrap()],
        "only the file system was asked"
    );
    let mut unreadable = CommandRunner::new(
        with_fs(),
        FakeHost {
            unreadable: true,
            ..FakeHost::default()
        },
    );
    assert_eq!(
        unreadable.inspect(&top(), &fs(), &path("@home")),
        Err(RunnerError::Failed)
    );
    let (exec, _) = unreadable.into_parts();
    assert_eq!(exec.seen.len(), 1, "nothing was listed");
    assert!(exec.unexpected.is_empty());
}

#[test]
fn a_command_that_fails_or_takes_too_long_is_said() {
    for (answer, why) in [
        (failed(), RunnerError::Failed),
        (Err(ExecError::TimedOut), RunnerError::TimedOut),
        (Err(ExecError::Spawn), RunnerError::Failed),
        (Err(ExecError::TooMuch), RunnerError::Failed),
    ] {
        let exec = with_fs().expect(Call::list(&top()).unwrap(), answer);
        let mut r = runner(exec, &table(""));
        assert_eq!(r.inspect(&top(), &fs(), &path("@home")), Err(why));
        done(r);
    }
}

// --- ours and the mounts of the runs -----------------------------------------------------------

#[test]
fn the_snapshots_of_ours_are_those_in_our_folder_with_our_name_and_a_parent() {
    let listing = format!(
        "{}{}{}{}{}{}{}{}",
        listed(256, "-", HOME, "@home"),
        listed(259, HOME, SNAP, &format!(".sysdeck-backup/{NAME}")),
        listed(
            260,
            "-",
            NESTED,
            ".sysdeck-backup/sysdeck-bak-20270115T080000Z-00000000000000cd"
        ),
        listed(261, HOME, NESTED, ".sysdeck-backup/mine"),
        listed(262, HOME, NESTED, &format!(".sysdeck-backup/{NAME}/inside")),
        listed(263, HOME, NESTED, &format!("other/.sysdeck-backup/{NAME}")),
        listed(264, HOME, NESTED, &format!(".sysdeck-backupx/{NAME}")),
        listed(
            265,
            HOME,
            "44444444-4444-4444-4444-444444444444",
            ".sysdeck-backup/sysdeck-bak-20270115T080000Z-00000000000000ce"
        ),
    );
    let exec = with_fs().expect(Call::list(&top()).unwrap(), ok(&listing));
    let mut r = runner(exec, &table(""));
    let found = r.ours(&top(), &fs()).unwrap();
    let ids: Vec<u64> = found.iter().map(|s| s.id).collect();
    assert_eq!(
        ids,
        [259, 265],
        "a name of ours without a parent, and anything else, is not ours"
    );
    assert_eq!(found[0], snap(259));
    done(r);
}

#[test]
fn the_mounts_of_runs_are_the_ones_of_btrfs_directly_under_the_folder_with_the_name_of_a_run() {
    let extra = format!(
        "71 62 0:61 /.sysdeck-backup/x {RUN_DIR}/00000000000000cd ro - btrfs /dev/vdb ro\n\
         72 62 0:62 / {RUN_DIR}/00000000000000ef-top rw - btrfs /dev/vdb rw\n\
         73 62 0:63 / {RUN_DIR}/00000000000000aa rw - ext4 /dev/vdz rw\n\
         74 62 0:64 / {RUN_DIR}/nothing rw - btrfs /dev/vdb rw\n\
         75 62 0:65 / {RUN_DIR}/00000000000000bb/deeper rw - btrfs /dev/vdb rw\n\
         76 62 0:66 / /elsewhere/00000000000000cc rw - btrfs /dev/vdb rw\n"
    );
    let mut r = runner(FakeExec::new(), &table(&extra));
    let found = r.mounted(Path::new(RUN_DIR)).unwrap();
    let seen: Vec<(String, bool)> = found.iter().map(|m| (m.run.to_string(), m.top)).collect();
    assert_eq!(
        seen,
        [
            ("00000000000000ab".to_owned(), true),
            ("00000000000000cd".to_owned(), false),
            ("00000000000000ef".to_owned(), true)
        ]
    );
    assert_eq!(
        found[1].at,
        PathBuf::from(format!("{RUN_DIR}/00000000000000cd"))
    );
    let mut unreadable = CommandRunner::new(
        FakeExec::new(),
        FakeHost {
            unreadable: true,
            ..FakeHost::default()
        },
    );
    assert_eq!(
        unreadable.mounted(Path::new(RUN_DIR)),
        Err(RunnerError::Failed)
    );
}

#[test]
fn a_mount_at_the_place_that_is_not_btrfs_is_not_the_top_level() {
    let ext4 = table("").replace("shared:253 - btrfs", "shared:253 - ext4");
    let mut r = runner(with_fs(), &ext4);
    assert_eq!(
        r.inspect(&top(), &fs(), &path("@home")),
        Err(RunnerError::Failed)
    );
    let (exec, _) = r.into_parts();
    assert_eq!(exec.seen.len(), 1, "nothing was listed");
}
