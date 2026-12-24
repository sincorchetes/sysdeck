//! The programs that take no arguments (`sysdeck_cli::plain`) are started by units that give them
//! none: a unit that did would find the argument refused. This reads the units of `packaging/` and
//! the `ExecStart` of the Nix files, and says it.

#![allow(clippy::unwrap_used)]

mod common;

use common::{arguments_of, lines_that_start_programs};

/// The programs that call `plain` at the start of `main`.
const PLAIN: &[&str] = &[
    "sysdeckd",
    "sysdeck-powerd",
    "sysdeck-gpud",
    "sysdeck-priorityd",
    "sysdeck-signalsd",
    "sysdeck-sysctld",
    "sysdeck-netd",
    "sysdeck-logindd",
    "sysdeck-selinuxd",
    "sysdeck-repod",
    "sysdeck-groupd",
    "sysdeck-ufwd",
    "sysdeck-ufw-run",
    "sysdeck-zfsd",
    "sysdeck-backupd",
    "sysdeck-bar",
    "sysdeck-lock",
    "sysdeck-notifyd",
    "sysdeck-polkit",
    "sysdeck-greeter",
    "sysdeck-printingd",
    "sysdeck-printing-jobs",
    "sysdeck-clipboard-search",
    "sysdeck-keyring-login",
    "sysdeck-keyring-prompt",
    "sysdeck-keyring-search",
    "sysdeck-finder-scan",
    "sysdeck-backup-watch",
    "sysdeck-clipboardd",
];

/// The lines of units that start a program of `PLAIN` today: fewer means the reading broke.
const UNITS_READ: usize = 15;

#[test]
fn no_unit_gives_an_argument_to_a_program_that_takes_none() {
    let lines = lines_that_start_programs();
    let mut seen = 0;
    for (path, line) in &lines {
        for program in PLAIN {
            let Some(arguments) = arguments_of(line, program) else {
                continue;
            };
            seen += 1;
            assert_eq!(arguments, "", "{path}: {line}");
        }
    }
    // The test would pass on nothing: the units of the services are there to be read. The bar, the
    // lock screen and the like are started by the window manager, with no unit to read, so the
    // floor is the units the first batch found.
    assert!(
        seen >= UNITS_READ,
        "only {seen} lines found, {UNITS_READ} were there"
    );
}

#[test]
fn the_reading_tells_an_argument_from_a_longer_name() {
    assert_eq!(
        arguments_of("ExecStart=@LIBEXECDIR@/sysdeckd", "sysdeckd"),
        Some("")
    );
    assert_eq!(
        arguments_of("ExecStart=@LIBEXECDIR@/sysdeckd x", "sysdeckd"),
        Some("x")
    );
    assert_eq!(
        arguments_of("ExecStart = \"${bin}/sysdeckd\";", "sysdeckd"),
        Some("")
    );
    assert_eq!(
        arguments_of("ExecStart=@LIBEXECDIR@/sysdeckd-other", "sysdeckd"),
        None
    );
    assert_eq!(
        arguments_of("ExecStart=@LIBEXECDIR@/sysdeck-fand", "sysdeckd"),
        None
    );
}

#[test]
fn a_unit_name_that_holds_a_program_name_is_not_the_program() {
    assert_eq!(
        arguments_of("x /run/sysdeck-backupd.service.d/a.conf", "sysdeck-backupd"),
        None
    );
}
