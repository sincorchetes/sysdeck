//! `sysdeck-backup-capture [--repository F] [--key F] [--pin F] [--recovery F] [--volumes F]
//! [--exclude F] [--mount-root D]` serves one copy, or the question whether the destination is there,
//! on the connection that systemd gives it as its standard input and output (`Accept=yes`).
//! The key is the credential `repokey` of the unit. The options are for a trial on a machine of
//! its own; the unit gives none. They are read with `sysdeck-cli`.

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

use sysdeck_backup_capture::{Lazy, Paths, cli};
use sysdeck_backup_wire::serve_capture;
use sysdeck_cli::{Opt, Rest, Spec, Version, Words, handle};

/// The driver has this long to say what it wants.
const REQUEST_WAIT: Duration = Duration::from_secs(30);
/// The exit of a copy that was cancelled: the same as a process ended by `SIGTERM`.
const CANCELLED: i32 = 143;

const SPEC: Spec<'static> = Spec {
    name: "sysdeck-backup-capture",
    about: "Serves one copy, or the question whether the destination is there, on the connection that systemd gives it as its input and output (Accept=yes). The key is the credential repokey of the unit. The options are for a trial on a machine of its own: the unit gives none.",
    usage: "[OPTIONS]",
    options: &[
        cli::REPOSITORY,
        cli::KEY,
        cli::PIN,
        cli::RECOVERY,
        Opt {
            long: "volumes",
            short: None,
            value: Some("FILE"),
            help: "The volumes that may be copied, and the path each is recorded under.",
        },
        Opt {
            long: "exclude",
            short: None,
            value: Some("FILE"),
            help: "What a copy leaves out besides the fixed list.",
        },
        Opt {
            long: "mount-root",
            short: None,
            value: Some("DIR"),
            help: "Where the snapshots are mounted.",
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
    cli::place(&parsed, "volumes", &mut paths.volumes);
    cli::place(&parsed, "exclude", &mut paths.exclude);
    cli::place(&parsed, "mount-root", &mut paths.mount_root);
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
    // Ready when it is asked and not before: the schedule asks whether the destination is there.
    let mut class = Lazy::new(paths.clone());
    // A copy that the driver gave up cannot be stopped in the library: the process ends.
    let served = serve_capture(&stream, &mut class, || std::process::exit(CANCELLED));
    if let Some(left) = class.unforgotten() {
        eprintln!("snapshot {left} lost something and could not be forgotten: remove it");
    }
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
        assert_eq!(paths.volumes, PathBuf::from("/etc/sysdeck/backup-volumes"));
        assert_eq!(paths.key, PathBuf::from("/c/repokey"));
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
            "--volumes",
            "/v",
            "--exclude",
            "/e",
            "--mount-root",
            "/m",
        ])
        .0
        .unwrap();
        assert_eq!(paths.repository, PathBuf::from("/r"));
        assert_eq!(paths.key, PathBuf::from("/k"));
        assert_eq!(paths.pin, PathBuf::from("/p"));
        assert_eq!(paths.recovery, PathBuf::from("/y"));
        assert_eq!(paths.volumes, PathBuf::from("/v"));
        assert_eq!(paths.exclude, PathBuf::from("/e"));
        assert_eq!(paths.mount_root, PathBuf::from("/m"));
    }

    #[test]
    fn the_last_value_wins_and_a_dash_is_part_of_a_value() {
        let paths = read(&["--volumes", "/a", "--volumes", "--b"]).0.unwrap();
        assert_eq!(paths.volumes, PathBuf::from("--b"));
    }

    #[test]
    fn the_help_and_the_version_end_with_zero() {
        let (paths, out, err) = read(&["-h"]);
        assert_eq!(paths.err(), Some(0));
        assert!(out.contains("--mount-root DIR") && err.is_empty(), "{out}");
        let (paths, out, _) = read(&["--version"]);
        assert_eq!(paths.err(), Some(0));
        assert!(out.starts_with("sysdeck-backup-capture "), "{out}");
    }

    #[test]
    fn what_is_not_an_option_of_this_program_ends_with_two() {
        for list in [
            &["--bogus"][..],
            &["--volumes"],
            &["word"],
            &["--restore-root", "/x"],
        ] {
            let (paths, out, err) = read(list);
            assert_eq!(paths.err(), Some(2), "{list:?}");
            assert!(out.is_empty());
            assert!(
                err.contains("Try 'sysdeck-backup-capture --help'."),
                "{err}"
            );
        }
    }
}
