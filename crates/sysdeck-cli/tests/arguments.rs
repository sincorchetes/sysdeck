//! The programs that read their own arguments from a table are started by units that give them
//! exactly those, and no others: what a unit gives is fixed here, so a change of the unit or of the
//! table that does not match the other shows up. Reads the units of `packaging/` and the
//! `ExecStart` of the Nix files.

#![allow(clippy::unwrap_used)]

mod common;

use common::{arguments_of, lines_that_start_programs};

/// The program, the arguments the units give it (one entry for each different line), and whether a
/// unit that starts it is there to be read (a program the window manager or a service of D-Bus
/// starts has none in `packaging/`).
const GIVEN: &[(&str, &[&str], bool)] = &[
    // `ExecStart` gives none; `ExecStopPost` gives `--restore`.
    ("sysdeck-fand", &["", "--restore"], true),
    ("sysdeck-sessiond", &[""], true),
    ("sysdeck-keyringd", &[""], true),
    // The number of the terminal of the greeter.
    ("sysdeck-entryd", &["1"], true),
    // The classes of the backups: the class, then the tools and what each one is held to.
    (
        "sysdeck-backup-run",
        &[
            "snapshot --bin-dir @TOOLDIR@ --volumes /etc/sysdeck/backup-volumes",
            "mount --bin-dir @TOOLDIR@ --mount-root /run/sysdeck-backup-mnt",
        ],
        true,
    ),
    (
        "sysdeck-backup-run-zfs",
        &[
            "zfs-snapshot --bin-dir @TOOLDIR@ --volumes /etc/sysdeck/backup-volumes",
            "zfs-mount --bin-dir @TOOLDIR@ --mount-root /run/sysdeck-backup-mnt",
        ],
        true,
    ),
    (
        "sysdeck-backup-run-btrfs",
        &[
            "btrfs-snapshot --bin-dir @TOOLDIR@ --mount-root /run/sysdeck-backup-mnt --volumes /etc/sysdeck/backup-volumes",
            "btrfs-mount --bin-dir @TOOLDIR@ --mount-root /run/sysdeck-backup-mnt",
        ],
        true,
    ),
    // The units of the capture, maintenance, restore and the calendar give none: the options are
    // for a trial on a machine of its own.
    ("sysdeck-backup-capture", &[""], true),
    ("sysdeck-backup-maintain", &[""], true),
    ("sysdeck-backup-restorer", &[""], true),
    ("sysdeck-backup-schedule", &[""], true),
    // The driver of a run: it serves with the socket of the class that copies, or none (a trial),
    // and sweeps when it stops. The guest unit serves and sweeps; `@LIBVIRT@` is nothing, or the word
    // that says libvirt asks polkit, where its configuration cannot be read (NixOS).
    ("sysdeck-backup-cycle", &["@CAPTURE@", "sweep"], true),
    (
        "sysdeck-backup-guest-run",
        &["serve @LIBVIRT@", "sweep"],
        true,
    ),
    // One unit for each class of ZFS.
    (
        "sysdeck-zfs-run",
        &["read", "dataset", "pool", "create", "destroy", "key"],
        true,
    ),
];

#[test]
fn every_unit_gives_a_program_what_its_table_takes_and_nothing_else() {
    let lines = lines_that_start_programs();
    for (program, allowed, in_units) in GIVEN {
        let mut seen: Vec<&str> = Vec::new();
        for (path, line) in &lines {
            let Some(arguments) = arguments_of(line, program) else {
                continue;
            };
            assert!(
                allowed.contains(&arguments),
                "{path}: {line}: {program} takes {allowed:?}"
            );
            if !seen.contains(&arguments) {
                seen.push(arguments);
            }
        }
        if *in_units {
            for argument in *allowed {
                assert!(
                    seen.contains(argument),
                    "no unit gives {program} {argument:?}: {seen:?}"
                );
            }
        }
    }
}
