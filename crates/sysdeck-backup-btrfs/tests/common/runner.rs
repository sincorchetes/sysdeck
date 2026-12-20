//! The runner over a command layer that is a script: what each test needs to say what the commands
//! answered and what the table of mounts was.

#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;

use super::*;
use sysdeck_backup_btrfs::{CommandRunner, ExecError, FakeExec, FakeHost, Output, SnapRef};

pub type Runner = CommandRunner<FakeExec, FakeHost>;

pub fn host(table: &str) -> FakeHost {
    FakeHost {
        table: table.to_owned(),
        ..FakeHost::default()
    }
}

pub fn runner(exec: FakeExec, table: &str) -> Runner {
    CommandRunner::new(exec, host(table))
}

pub fn done(runner: Runner) {
    let (exec, _) = runner.into_parts();
    assert!(exec.unexpected.is_empty(), "{:?}", exec.unexpected);
    assert_eq!(exec.left(), 0, "a command that was expected was not made");
}

pub fn ok(text: &str) -> Result<Output, ExecError> {
    Ok(Output::ok(text))
}

pub fn failed() -> Result<Output, ExecError> {
    Ok(Output::failed())
}

pub fn on_top(subvolume: &str) -> PathBuf {
    top().join(subvolume)
}

pub fn snap_path() -> PathBuf {
    top().join(".sysdeck-backup").join(NAME)
}

pub fn list_home() -> String {
    format!(
        "{}{}{}{}",
        listed(256, "-", HOME, "@home"),
        listed(257, "-", NESTED, "@home/nested"),
        listed(
            260,
            "-",
            "22222222-2222-2222-2222-222222222222",
            "@home/nested/deeper"
        ),
        listed(
            261,
            "-",
            "33333333-3333-3333-3333-333333333333",
            "@homework"
        ),
    )
}

pub fn list_with_snapshot(parent: &str, id: u64, uuid: &str) -> String {
    format!(
        "{}{}",
        listed(256, "-", HOME, "@home"),
        listed(id, parent, uuid, &format!(".sysdeck-backup/{NAME}"))
    )
}

pub fn snap(id: u64) -> SnapRef {
    snap_ref(RUN, id)
}

/// What `btrfs filesystem show` printed of the top level.
pub const FS_SHOW: &str = "Label: none  uuid: d850e6f5-459f-44da-b3be-9a0168fd2c10
\tTotal devices 2 FS bytes used 224.00KiB
\tdevid    1 size 512.00MiB used 123.19MiB path /dev/vdb
\tdevid    2 size 512.00MiB used 123.19MiB path /dev/vdc

";

/// A script that begins by being asked which file system the top level is.
pub fn with_fs() -> FakeExec {
    FakeExec::new().expect(
        sysdeck_backup_btrfs::Call::fs_show(&top()).unwrap(),
        Ok(Output::ok(FS_SHOW)),
    )
}
