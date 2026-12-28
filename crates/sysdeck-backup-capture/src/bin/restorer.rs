//! `sysdeck-backup-restorer [--repository F] [--key F] [--pin F] [--recovery F] [--restore-root D]`
//! serves one restore on the connection that systemd gives it as its standard input and output
//! (`Accept=yes`): the line `restore ...` is answered when the folder is in the place of the person, or
//! with the word of why not. It holds `CAP_CHOWN` and nothing else (`docs/design/backups.md`).
//!
//! The key is the credential `repokey` of the unit. The options are for a trial on a machine of its own.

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
use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use sysdeck_backup_capture::{LazyRestorer, Paths, People, cli};
use sysdeck_backup_wire::serve_restore;
use sysdeck_cli::{Opt, Rest, Spec, Version, Words, handle};

/// The other end has this long to say what it wants.
const REQUEST_WAIT: Duration = Duration::from_secs(30);
/// The exit of a restore that was cancelled: the same as a process ended by `SIGTERM`.
const CANCELLED: i32 = 143;

const SPEC: Spec<'static> = Spec {
    name: "sysdeck-backup-restorer",
    about: "Serves one restore on the connection that systemd gives it as its input and output (Accept=yes): the line restore is answered when the folder is in the place of the person, or with the word of why not. It holds CAP_CHOWN and nothing else. The options are for a trial on a machine of its own: the unit gives none.",
    usage: "[OPTIONS]",
    options: &[
        cli::REPOSITORY,
        cli::KEY,
        cli::PIN,
        cli::RECOVERY,
        Opt {
            long: "restore-root",
            short: None,
            value: Some("DIR"),
            help: "Where a restore is done and where it is left for the person.",
        },
    ],
    rest: Rest::Refuse,
    words: Words::EN,
    version: Version::HERE,
};

/// The paths the options choose, or the code to end with after the help, the version or the reason
/// has been written.
fn options(
    args: &[OsString],
    out: &mut dyn Write,
    err: &mut dyn Write,
    mut paths: Paths,
) -> Result<Paths, u8> {
    let parsed = handle(&SPEC, args, out, err)?;
    cli::apply(&parsed, &mut paths);
    cli::place(&parsed, "restore-root", &mut paths.restore_root);
    Ok(paths)
}

fn credentials() -> PathBuf {
    std::env::var_os("CREDENTIALS_DIRECTORY").map_or_else(|| "/nonexistent".into(), PathBuf::from)
}

fn serve(paths: &Paths) -> ExitCode {
    let Ok(owned) = std::io::stdin().as_fd().try_clone_to_owned() else {
        return ExitCode::from(2);
    };
    let stream = UnixStream::from(owned);
    if stream.set_read_timeout(Some(REQUEST_WAIT)).is_err() {
        return ExitCode::from(2);
    }
    let mut class = LazyRestorer::new(paths.clone(), People::of_the_system());
    // A restore that the other end gave up cannot be stopped in the middle of the writer: the process
    // ends, and the next one takes what it left.
    let served = serve_restore(&stream, &mut class, || std::process::exit(CANCELLED));
    match served {
        Ok(served) if class.unready.is_none() => {
            eprintln!("served: {served:?}");
            ExitCode::SUCCESS
        }
        _ => ExitCode::from(1),
    }
}

fn main() -> ExitCode {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let paths = match options(
        &args,
        &mut std::io::stdout().lock(),
        &mut std::io::stderr().lock(),
        Paths::system(&credentials()),
    ) {
        Ok(paths) => paths,
        Err(code) => return ExitCode::from(code),
    };
    serve(&paths)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    fn read(list: &[&str]) -> (Result<Paths, u8>, String, String) {
        let args: Vec<OsString> = list.iter().map(OsString::from).collect();
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let paths = options(&args, &mut out, &mut err, Paths::system(Path::new("/c")));
        (
            paths,
            String::from_utf8(out).unwrap(),
            String::from_utf8(err).unwrap(),
        )
    }

    #[test]
    fn the_unit_gives_none_and_the_paths_are_the_ones_of_the_system() {
        let paths = read(&[]).0.unwrap();
        assert_eq!(
            paths.restore_root,
            PathBuf::from("/var/lib/sysdeck-backup-restore")
        );
    }

    #[test]
    fn each_option_of_a_trial_moves_its_own_path() {
        let paths = read(&[
            "--repository",
            "/r",
            "--key",
            "/k",
            "--pin",
            "/p",
            "--recovery",
            "/y",
            "--restore-root",
            "/w",
        ])
        .0
        .unwrap();
        assert_eq!(paths.repository, PathBuf::from("/r"));
        assert_eq!(paths.key, PathBuf::from("/k"));
        assert_eq!(paths.pin, PathBuf::from("/p"));
        assert_eq!(paths.recovery, PathBuf::from("/y"));
        assert_eq!(paths.restore_root, PathBuf::from("/w"));
    }

    #[test]
    fn the_last_value_wins_and_a_dash_is_part_of_a_value() {
        let paths = read(&["--restore-root", "/a", "--restore-root", "--b"])
            .0
            .unwrap();
        assert_eq!(paths.restore_root, PathBuf::from("--b"));
    }

    #[test]
    fn the_help_and_the_version_end_with_zero() {
        let (paths, out, err) = read(&["-h"]);
        assert_eq!(paths.err(), Some(0));
        assert!(
            out.contains("--restore-root DIR") && err.is_empty(),
            "{out}"
        );
        let (paths, out, _) = read(&["--version"]);
        assert_eq!(paths.err(), Some(0));
        assert!(out.starts_with("sysdeck-backup-restorer "), "{out}");
    }

    #[test]
    fn what_is_not_an_option_of_this_program_ends_with_two() {
        for list in [
            &["--bogus"][..],
            &["--restore-root"],
            &["word"],
            &["--volumes", "/x"],
        ] {
            let (paths, out, err) = read(list);
            assert_eq!(paths.err(), Some(2), "{list:?}");
            assert!(out.is_empty());
            assert!(
                err.contains("Try 'sysdeck-backup-restorer --help'."),
                "{err}"
            );
        }
    }
}
