#![cfg_attr(test, allow(clippy::unwrap_used))]
//! `sysdeck-backup-schedule [options]`: one pass of the calendar, which the timer starts every
//! hour. It ends 0 when nothing failed (a disk that is away and a copy that is not due are not
//! failures), 1 when something did, and 2 when it could not begin: the list of volumes or the
//! profile cannot be read. Options, for a trial on a machine of its own: `--volumes`, `--history`,
//! `--profile`, `--capture`, `--cycle`.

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
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

use sysdeck_backup_cycle::Paths;
use sysdeck_backup_schedule::{CAPTURE_SOCKET, CaptureSocket, CycleSocket, PROFILE_FILE, pass};
use sysdeck_backup_state::load_profile;
use sysdeck_cli::{Opt, Rest, Spec, Version, Words, handle};

struct Options {
    volumes: PathBuf,
    history: PathBuf,
    profile: PathBuf,
    capture: PathBuf,
    cycle: PathBuf,
}

const SPEC: Spec<'static> = Spec {
    name: "sysdeck-backup-schedule",
    about: "One pass of the calendar, which the timer starts every hour. It ends 0 when nothing failed (a disk that is away and a copy that is not due are not failures), 1 when something did, and 2 when it could not begin: the list of volumes or the profile cannot be read. The options are for a trial on a machine of its own: the unit gives none.",
    usage: "[OPTIONS]",
    options: &[
        Opt {
            long: "volumes",
            short: None,
            value: Some("FILE"),
            help: "The list of volumes.",
        },
        Opt {
            long: "history",
            short: None,
            value: Some("FILE"),
            help: "The history of the runs.",
        },
        Opt {
            long: "profile",
            short: None,
            value: Some("FILE"),
            help: "The profile of the calendar.",
        },
        Opt {
            long: "capture",
            short: None,
            value: Some("SOCKET"),
            help: "The socket of the class that copies.",
        },
        Opt {
            long: "cycle",
            short: None,
            value: Some("SOCKET"),
            help: "The socket of the driver of a run.",
        },
    ],
    rest: Rest::Refuse,
    words: Words::EN,
    version: Version::HERE,
};

/// What the options choose, or the code to end with after the help, the version or the reason has
/// been written.
fn options(args: &[OsString], out: &mut dyn Write, err: &mut dyn Write) -> Result<Options, u8> {
    let parsed = handle(&SPEC, args, out, err)?;
    let system = Paths::system();
    let chosen = |long: &str, default: PathBuf| parsed.value(long).map_or(default, PathBuf::from);
    Ok(Options {
        volumes: chosen("volumes", system.volumes),
        history: chosen("history", system.history),
        profile: chosen("profile", PROFILE_FILE.into()),
        capture: chosen("capture", CAPTURE_SOCKET.into()),
        cycle: chosen("cycle", system.cycle_socket),
    })
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn main() -> ExitCode {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let chosen = match options(
        &args,
        &mut std::io::stdout().lock(),
        &mut std::io::stderr().lock(),
    ) {
        Ok(chosen) => chosen,
        Err(code) => return ExitCode::from(code),
    };
    let Ok(volumes) = sysdeck_backup_lvm::load_volumes(&chosen.volumes) else {
        eprintln!("the list of volumes cannot be read: nothing is scheduled");
        return ExitCode::from(2);
    };
    let profile = match load_profile(&chosen.profile) {
        Ok(profile) => profile,
        Err(why) => {
            eprintln!("the profile cannot be used ({why}): nothing is scheduled");
            return ExitCode::from(2);
        }
    };
    let summary = pass(
        &volumes,
        &profile,
        &chosen.history,
        &mut now,
        &mut CaptureSocket::new(chosen.capture),
        &mut CycleSocket::new(chosen.cycle),
    );
    eprintln!(
        "pass: {} not due, {} done, {} offline, {} busy, {} failed",
        summary.not_due, summary.done, summary.offline, summary.busy, summary.failed
    );
    if summary.is_clean() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(list: &[&str]) -> (Result<Options, u8>, String, String) {
        let args: Vec<OsString> = list.iter().map(OsString::from).collect();
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let chosen = options(&args, &mut out, &mut err);
        (
            chosen,
            String::from_utf8(out).unwrap(),
            String::from_utf8(err).unwrap(),
        )
    }

    #[test]
    fn the_unit_gives_none_and_the_places_are_the_ones_of_the_system() {
        let chosen = read(&[]).0.unwrap();
        let system = Paths::system();
        assert_eq!(chosen.volumes, system.volumes);
        assert_eq!(chosen.history, system.history);
        assert_eq!(chosen.cycle, system.cycle_socket);
        assert_eq!(chosen.profile, PathBuf::from(PROFILE_FILE));
        assert_eq!(chosen.capture, PathBuf::from(CAPTURE_SOCKET));
    }

    #[test]
    fn each_option_of_a_trial_moves_its_own_place() {
        let chosen = read(&[
            "--volumes",
            "/v",
            "--history",
            "/h",
            "--profile",
            "/p",
            "--capture",
            "/c",
            "--cycle",
            "/y",
        ])
        .0
        .unwrap();
        assert_eq!(chosen.volumes, PathBuf::from("/v"));
        assert_eq!(chosen.history, PathBuf::from("/h"));
        assert_eq!(chosen.profile, PathBuf::from("/p"));
        assert_eq!(chosen.capture, PathBuf::from("/c"));
        assert_eq!(chosen.cycle, PathBuf::from("/y"));
    }

    #[test]
    fn the_last_value_wins_and_a_dash_is_part_of_a_value() {
        let chosen = read(&["--cycle", "/a", "--cycle", "--b"]).0.unwrap();
        assert_eq!(chosen.cycle, PathBuf::from("--b"));
    }

    #[test]
    fn the_help_and_the_version_end_with_zero() {
        let (chosen, out, err) = read(&["-h"]);
        assert_eq!(chosen.err(), Some(0));
        assert!(out.contains("--cycle SOCKET") && err.is_empty(), "{out}");
        let (chosen, out, _) = read(&["--version"]);
        assert_eq!(chosen.err(), Some(0));
        assert!(out.starts_with("sysdeck-backup-schedule "), "{out}");
    }

    #[test]
    fn what_is_not_an_option_of_this_program_ends_with_two() {
        for list in [&["--bogus"][..], &["--cycle"], &["word"], &["--key", "/x"]] {
            let (chosen, out, err) = read(list);
            assert_eq!(chosen.err(), Some(2), "{list:?}");
            assert!(out.is_empty());
            assert!(
                err.contains("Try 'sysdeck-backup-schedule --help'."),
                "{err}"
            );
        }
    }
}
