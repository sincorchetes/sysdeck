//! `sysdeck-backup-guest-run serve [libvirt-asks-polkit] | sweep | pin <uuid>`: see `docs/design/backups.md`. The command
//! line is read first with `sysdeck-cli`, which answers `-h` and `--version`; the three words are
//! still told and checked by `args.rs` of the library, the only authority of what they mean.

// What can panic or wrap is refused when the program is built, not found when it runs (L11 of
// `docs/design/security-audit.md`). The tests may.
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects
    )
)]

use std::ffi::OsString;
use std::process::ExitCode;

use sysdeck_cli::{Rest, Spec, Version, Words, handle};

const SPEC: Spec<'static> = Spec {
    name: "sysdeck-backup-guest-run",
    about: "Freezes the libvirt guests around a snapshot of a volume, with no capability. serve serves the connection that systemd accepted (Accept=yes), once the configuration of libvirt says that it asks polkit about each call, or the unit says so with libvirt-asks-polkit; sweep thaws what a run that is dead left frozen; pin prints the pin of the disks of a machine, for the profile.",
    usage: "serve [libvirt-asks-polkit] | sweep | pin UUID",
    options: &[],
    rest: Rest::Collect,
    words: Words::EN,
    version: Version::HERE,
};

fn main() -> ExitCode {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let words = match handle(
        &SPEC,
        &args,
        &mut std::io::stdout().lock(),
        &mut std::io::stderr().lock(),
    ) {
        Ok(parsed) => parsed.rest,
        Err(code) => return ExitCode::from(code),
    };
    sysdeck_backup_guest_run::run(&words)
}
