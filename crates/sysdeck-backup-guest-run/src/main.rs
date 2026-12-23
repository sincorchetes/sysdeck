//! `sysdeck-backup-guest-run serve | sweep | pin <uuid>`: see `docs/design/backups.md`.

use std::ffi::OsString;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    sysdeck_backup_guest_run::run(&args)
}
