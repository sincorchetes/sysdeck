//! The runner mounts and unmounts, and deletes one snapshot that it has read again.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::path::PathBuf;

use common::*;
use sysdeck_backup_btrfs::{
    BtrfsRunner, Call, CommandRunner, ExecError, FakeExec, FakeHost, Output,
};
use sysdeck_backup_snap::RunnerError;

// --- mounts ---------------------------------------------------------------------------------------

fn mounted_snapshot_table() -> String {
    table(&format!(
        "70 62 0:60 /.sysdeck-backup/{NAME} {RUN_DIR}/00000000000000ab ro,nosuid,nodev,noexec,relatime - btrfs /dev/vdb rw,subvolid=259\n"
    ))
}

#[test]
fn a_snapshot_is_mounted_by_its_id_after_it_is_read_again_and_what_is_mounted_is_checked() {
    let at = PathBuf::from(format!("{RUN_DIR}/00000000000000ab"));
    let exec = with_fs()
        .expect(
            Call::list(&top()).unwrap(),
            ok(&list_with_snapshot(HOME, 259, SNAP)),
        )
        .expect(Call::mount_snapshot(&fs(), 259, &at).unwrap(), ok(""));
    let mut r = runner(exec, &mounted_snapshot_table());
    assert_eq!(r.mount_snapshot(&top(), &snap(259), &at), Ok(()));
    done(r);
}

#[test]
fn a_snapshot_that_is_not_the_one_that_was_seen_is_not_mounted() {
    let at = PathBuf::from(format!("{RUN_DIR}/00000000000000ab"));
    let cases = [
        (listed(256, "-", HOME, "@home"), RunnerError::Gone),
        (list_with_snapshot(HOME, 999, SNAP), RunnerError::Failed),
        (list_with_snapshot(HOME, 259, NESTED), RunnerError::Failed),
        (list_with_snapshot(NESTED, 259, SNAP), RunnerError::Failed),
        (list_with_snapshot("-", 259, SNAP), RunnerError::Failed),
    ];
    for (listing, why) in cases {
        let exec = with_fs().expect(Call::list(&top()).unwrap(), ok(&listing));
        let mut r = runner(exec, &mounted_snapshot_table());
        assert_eq!(
            r.mount_snapshot(&top(), &snap(259), &at),
            Err(why),
            "{listing}"
        );
        done(r);
    }
}

#[test]
fn a_mount_that_is_not_the_snapshot_read_only_is_let_go_and_is_a_failure() {
    let at = PathBuf::from(format!("{RUN_DIR}/00000000000000ab"));
    let wrong = [
        table(""),
        mounted_snapshot_table().replace(" ro,nosuid", " rw,nosuid"),
        mounted_snapshot_table().replace(&format!("/.sysdeck-backup/{NAME}"), "/@home"),
        mounted_snapshot_table().replace("- btrfs", "- ext4"),
    ];
    for text in wrong {
        let exec = with_fs()
            .expect(
                Call::list(&top()).unwrap(),
                ok(&list_with_snapshot(HOME, 259, SNAP)),
            )
            .expect(Call::mount_snapshot(&fs(), 259, &at).unwrap(), ok(""))
            .expect(Call::unmount(&at).unwrap(), ok(""));
        let mut r = runner(exec, &text);
        assert_eq!(
            r.mount_snapshot(&top(), &snap(259), &at),
            Err(RunnerError::Failed)
        );
        done(r);
    }
}

#[test]
fn the_top_level_is_mounted_where_nothing_is_and_a_mount_that_fails_is_a_failure() {
    let at = top();
    let exec = FakeExec::new()
        .expect(Call::fs_devices(&fs()), ok(FS_SHOW))
        .expect(Call::mount_top(&fs(), &at).unwrap(), ok(""));
    let mut r = runner(exec, "36 29 0:30 / /run rw - tmpfs tmpfs rw\n");
    assert_eq!(r.mount_top(&fs(), &at), Ok(()));
    done(r);
    let mut busy = runner(FakeExec::new(), &table(""));
    assert_eq!(busy.mount_top(&fs(), &at), Err(RunnerError::Busy));
    let mut unreadable = CommandRunner::new(
        FakeExec::new(),
        FakeHost {
            unreadable: true,
            ..FakeHost::default()
        },
    );
    assert_eq!(unreadable.mount_top(&fs(), &at), Err(RunnerError::Failed));
    let exec = FakeExec::new()
        .expect(Call::fs_devices(&fs()), ok(FS_SHOW))
        .expect(Call::mount_top(&fs(), &at).unwrap(), failed());
    let mut r = runner(exec, "36 29 0:30 / /run rw - tmpfs tmpfs rw\n");
    assert_eq!(r.mount_top(&fs(), &at), Err(RunnerError::Failed));
    done(r);
}

#[test]
fn what_is_mounted_is_unmounted_what_is_not_is_gone_and_what_is_held_is_busy() {
    let at = top();
    let exec = FakeExec::new().expect(Call::unmount(&at).unwrap(), ok(""));
    let mut r = runner(exec, &table(""));
    assert_eq!(r.unmount(&at), Ok(()));
    done(r);
    let mut gone = runner(FakeExec::new(), "36 29 0:30 / /run rw - tmpfs tmpfs rw\n");
    assert_eq!(
        gone.unmount(&at),
        Err(RunnerError::Gone),
        "no command for what is not mounted"
    );
    done(gone);
    // It cannot be let go and is still there, or is not there any more when it is read again.
    let exec = FakeExec::new().expect(Call::unmount(&at).unwrap(), failed());
    let mut busy = runner(exec, &table(""));
    assert_eq!(busy.unmount(&at), Err(RunnerError::Busy));
    done(busy);
    let exec = FakeExec::new().expect(Call::unmount(&at).unwrap(), failed());
    let mut host = host(&table(""));
    host.after
        .push_back("36 29 0:30 / /run rw - tmpfs tmpfs rw\n".to_owned());
    let mut raced = CommandRunner::new(exec, host);
    assert_eq!(raced.unmount(&at), Err(RunnerError::Gone));
    let exec = FakeExec::new().expect(Call::unmount(&at).unwrap(), Err(ExecError::TimedOut));
    let mut slow = runner(exec, &table(""));
    assert_eq!(slow.unmount(&at), Err(RunnerError::TimedOut));
    let mut unreadable = CommandRunner::new(
        FakeExec::new(),
        FakeHost {
            unreadable: true,
            ..FakeHost::default()
        },
    );
    assert_eq!(unreadable.unmount(&at), Err(RunnerError::Failed));
}

// --- destroy --------------------------------------------------------------------------------------

fn destroying(
    listing: &str,
    shown: Option<String>,
    deleted: Option<Result<Output, ExecError>>,
    table_text: &str,
) -> Runner {
    let mut exec = with_fs().expect(Call::list(&top()).unwrap(), ok(listing));
    if let Some(text) = shown {
        exec = exec.expect(Call::show(&snap_path()).unwrap(), ok(&text));
    }
    if let Some(answer) = deleted {
        exec = exec.expect(Call::delete(&snap_path()).unwrap(), answer);
    }
    runner(exec, table_text)
}

#[test]
fn one_snapshot_is_deleted_when_it_is_in_our_folder_read_only_and_the_one_that_was_seen() {
    let shown = show_snapshot(HOME, "readonly", 259, SNAP);
    let mut r = destroying(
        &list_with_snapshot(HOME, 259, SNAP),
        Some(shown),
        Some(ok("Delete subvolume 259\n")),
        &table(""),
    );
    assert_eq!(r.destroy(&top(), &snap(259)), Ok(()));
    done(r);
}

#[test]
fn a_snapshot_that_is_not_there_is_gone_and_one_that_is_another_is_never_deleted() {
    let mut gone = destroying(&listed(256, "-", HOME, "@home"), None, None, &table(""));
    assert_eq!(gone.destroy(&top(), &snap(259)), Err(RunnerError::Gone));
    done(gone);
    for listing in [
        list_with_snapshot(HOME, 999, SNAP),
        list_with_snapshot(HOME, 259, NESTED),
        list_with_snapshot(NESTED, 259, SNAP),
        list_with_snapshot("-", 259, SNAP),
    ] {
        let mut r = destroying(&listing, None, None, &table(""));
        assert_eq!(
            r.destroy(&top(), &snap(259)),
            Err(RunnerError::Failed),
            "{listing}"
        );
        done(r);
    }
}

#[test]
fn a_snapshot_that_is_not_read_only_or_is_of_another_parent_is_not_deleted() {
    for shown in [
        show_snapshot(HOME, "-", 259, SNAP),
        show_snapshot(NESTED, "readonly", 259, SNAP),
        show_snapshot("-", "readonly", 259, SNAP),
        "garbage".to_owned(),
    ] {
        let mut r = destroying(
            &list_with_snapshot(HOME, 259, SNAP),
            Some(shown),
            None,
            &table(""),
        );
        assert_eq!(r.destroy(&top(), &snap(259)), Err(RunnerError::Failed));
        done(r);
    }
}

#[test]
fn a_delete_that_fails_is_busy_only_when_the_snapshot_is_mounted_somewhere() {
    let shown = show_snapshot(HOME, "readonly", 259, SNAP);
    let listing = list_with_snapshot(HOME, 259, SNAP);
    let mut busy = destroying(
        &listing,
        Some(shown.clone()),
        Some(failed()),
        &mounted_snapshot_table(),
    );
    assert_eq!(busy.destroy(&top(), &snap(259)), Err(RunnerError::Busy));
    let mut plain = destroying(&listing, Some(shown.clone()), Some(failed()), &table(""));
    assert_eq!(plain.destroy(&top(), &snap(259)), Err(RunnerError::Failed));
    let mut slow = destroying(
        &listing,
        Some(shown),
        Some(Err(ExecError::TimedOut)),
        &table(""),
    );
    assert_eq!(slow.destroy(&top(), &snap(259)), Err(RunnerError::TimedOut));
}

// --- a file system that somebody has mounted read-only ----------------------------------------------

/// The mounts of one file system share its superblock: a read-write mount of the top level would make it
/// read-write for the one that mounted it read-only (found on a machine, "Btrfs, X4").
#[test]
fn a_file_system_that_is_mounted_read_only_is_not_mounted_and_nothing_is_run_to_mount_it() {
    let at = top();
    let elsewhere = |source: &str, fs_type: &str, options: &str| {
        format!("40 29 0:61 / /mnt/x ro,relatime - {fs_type} {source} {options}\n")
    };
    for (text, why) in [
        (
            elsewhere("/dev/vdb", "btrfs", "ro,discard=async,subvolid=5"),
            "a disk of the file system",
        ),
        (
            elsewhere("/dev/vdc", "btrfs", "ro,subvolid=5"),
            "the other disk of the two",
        ),
    ] {
        let exec = FakeExec::new().expect(Call::fs_devices(&fs()), ok(FS_SHOW));
        let mut r = runner(exec, &text);
        assert_eq!(r.mount_top(&fs(), &at), Err(RunnerError::Failed), "{why}");
        done(r);
    }
}

#[test]
fn what_is_mounted_read_only_and_is_not_this_file_system_does_not_stop_the_mount() {
    let at = top();
    for text in [
        "40 29 0:61 / /mnt/x ro - btrfs /dev/vdz ro,subvolid=5\n",
        "40 29 0:61 / /mnt/x ro - ext4 /dev/vdb ro,errors=remount-ro\n",
        "40 29 0:61 / /mnt/x ro - btrfs /dev/vdb rw,subvolid=5\n",
        "40 29 0:61 / /mnt/x ro - btrfs /dev/vdb rw,ro_thing=1\n",
        "40 29 0:61 / /mnt/x ro - btrfs /dev/vdb\n",
    ] {
        let exec = FakeExec::new()
            .expect(Call::fs_devices(&fs()), ok(FS_SHOW))
            .expect(Call::mount_top(&fs(), &at).unwrap(), ok(""));
        let mut r = runner(exec, text);
        assert_eq!(r.mount_top(&fs(), &at), Ok(()), "{text}");
        done(r);
    }
}

#[test]
fn a_file_system_whose_disks_cannot_be_read_is_not_mounted() {
    let at = top();
    for answer in [
        failed(),
        ok("nonsense"),
        ok("Label: none  uuid: x\n"),
        Err(ExecError::TimedOut),
    ] {
        let mut r = runner(
            FakeExec::new().expect(Call::fs_devices(&fs()), answer),
            "36 29 0:30 / /run rw - tmpfs tmpfs rw\n",
        );
        assert!(r.mount_top(&fs(), &at).is_err());
        done(r);
    }
}
