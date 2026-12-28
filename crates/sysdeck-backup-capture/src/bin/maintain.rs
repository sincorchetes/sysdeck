//! `sysdeck-backup-maintain [--repository F] [--key F] [--pin F] [--policy F]`: one round of
//! maintenance on the repository, as the user of the class that copies, with no capability: it
//! settles the snapshots of copies that lost something, forgets what the policy says, prunes what
//! no snapshot uses and what a cut copy left, and checks. It ends 0 when all went well, 75 when a
//! run that holds the repository stopped it (try again later) and 1 when somebody should look.
//! What it says is counts and names of steps, never a name from the repository.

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
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

use sysdeck_backup_capture::{
    Outcome, Paths, Report, Step, check_recovery, cli, destination_failing, load_policy, maintain,
    open_repository, read_pin,
};
use sysdeck_backup_repo::{RepoError, RepoPin, Repository};
use sysdeck_backup_state::{How, MAINTAINED_FILE, Maintained, Verdict, write_maintained};
use sysdeck_cli::{Opt, Rest, Spec, Version, Words, handle};

const POLICY: &str = "/etc/sysdeck/backup-retention";

/// `EX_TEMPFAIL`: the repository was held, and the next round will do it.
const LATER: u8 = 75;

type Options = (Paths, PathBuf, PathBuf);

const SPEC: Spec<'static> = Spec {
    name: "sysdeck-backup-maintain",
    about: "One round of maintenance on the repository, as the user of the class that copies, with no capability: it settles the snapshots of copies that lost something, forgets what the policy says, prunes what no snapshot uses and checks. It ends 0 when all went well, 75 when a run that holds the repository stopped it (try again later) and 1 when somebody should look. The options are for a trial on a machine of its own: the unit gives none.",
    usage: "[OPTIONS]",
    options: &[
        cli::REPOSITORY,
        cli::KEY,
        cli::PIN,
        cli::RECOVERY,
        Opt {
            long: "policy",
            short: None,
            value: Some("FILE"),
            help: "The policy of retention (by default /etc/sysdeck/backup-retention).",
        },
        Opt {
            long: "record",
            short: None,
            value: Some("FILE"),
            help: "Where the word of the last round is left.",
        },
    ],
    rest: Rest::Refuse,
    words: Words::EN,
    version: Version::HERE,
};

/// The places the options choose, or the code to end with after the help, the version or the
/// reason has been written.
fn options(
    args: &[OsString],
    out: &mut dyn Write,
    err: &mut dyn Write,
    mut paths: Paths,
) -> Result<Options, u8> {
    let parsed = handle(&SPEC, args, out, err)?;
    cli::apply(&parsed, &mut paths);
    let mut policy = PathBuf::from(POLICY);
    let mut record = PathBuf::from(MAINTAINED_FILE);
    cli::place(&parsed, "policy", &mut policy);
    cli::place(&parsed, "record", &mut record);
    Ok((paths, policy, record))
}

fn say<T>(name: &str, step: &Step<T>, done: impl Fn(&T) -> String) {
    let what = match step {
        Step::Done(done_with) => done(done_with),
        Step::Busy => "held by a run".to_owned(),
        Step::Skipped(skip) => format!("stopped by a guard: {skip:?}"),
        Step::NotRun => "not run".to_owned(),
    };
    eprintln!("{name}: {what}");
}

fn report(report: &Report) {
    say("incomplete", &report.settled, |s| {
        format!(
            "forgotten={} gone={} kept={}",
            s.forgotten.len(),
            s.gone.len(),
            s.kept.len()
        )
    });
    say("retention", &report.retention, |n| format!("forgotten={n}"));
    say("prune", &report.pruned, |p| {
        format!("packs={} bytes={}", p.packs_removed, p.bytes_removed)
    });
    say("check", &report.checked, |c| {
        format!("errors={} warnings={}", c.errors, c.warnings)
    });
    say("restore", &report.restored, |t| {
        format!("files={} bytes={} failed={}", t.files, t.bytes, t.failed)
    });
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Leaves what the round did where the service of the backups reads it. A record that cannot be written
/// is said and nothing else: the round's own result stands.
fn leave(path: &Path, record: &Maintained) {
    if write_maintained(path, record).is_err() {
        eprintln!("record: not written");
    }
}

/// The round did not end: the disk or the destination failed in the middle. Said as what it was when the
/// destination is no longer there, which the library cannot tell (it calls any failure of an open
/// repository damage).
fn interrupted(paths: &Paths, why: &RepoError, record: &Path) -> ExitCode {
    if destination_failing(paths) {
        eprintln!("failed: the destination went away in the middle of the round");
    } else {
        eprintln!("failed: {why}");
    }
    leave(
        record,
        &Maintained {
            at: now(),
            how: How::Interrupted,
            check: Verdict::NotRun,
            restore: Verdict::NotRun,
        },
    );
    ExitCode::from(1)
}

fn round(paths: &Paths, policy: &Path, record: &Path) -> ExitCode {
    let Ok(policy) = load_policy(policy) else {
        eprintln!("the policy is wrong: nothing was done");
        return ExitCode::from(2);
    };
    let (mut repo, pinned) = match (open_repository(paths), read_pin(paths)) {
        (Ok(repo), Ok(pinned)) => (repo, pinned),
        (Err(why), _) => return not_ready(&format!("{why:?}")),
        (_, Err(why)) => return not_ready(&format!("{why:?}")),
    };
    let live = repo.pin();
    if live.id != pinned {
        eprintln!("this is not the pinned repository: nothing was done");
        return ExitCode::from(1);
    }
    if let Err(why) = check_recovery(paths) {
        return not_ready(&format!("{why:?}"));
    }
    let pin = RepoPin {
        id: pinned,
        device: live.device,
    };
    match maintain(&mut repo, &pin, &policy) {
        Ok(done) => {
            report(&done);
            // A round that a copy held back learned nothing about the data, so it leaves the word of the
            // last round that did: an alarm must not be wiped out by a round that looked at nothing.
            if done.outcome() != Outcome::Later {
                leave(record, &done.record(now()));
            }
            match done.outcome() {
                Outcome::Well => ExitCode::SUCCESS,
                Outcome::Later => ExitCode::from(LATER),
                Outcome::Attention => ExitCode::from(1),
            }
        }
        Err(why) => interrupted(paths, &why, record),
    }
}

fn not_ready(why: &str) -> ExitCode {
    eprintln!("not ready: {why}");
    ExitCode::from(1)
}

fn credentials() -> PathBuf {
    std::env::var_os("CREDENTIALS_DIRECTORY").map_or_else(|| "/nonexistent".into(), PathBuf::from)
}

fn main() -> ExitCode {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let (paths, policy, record) = match options(
        &args,
        &mut std::io::stdout().lock(),
        &mut std::io::stderr().lock(),
        Paths::system(&credentials()),
    ) {
        Ok(chosen) => chosen,
        Err(code) => return ExitCode::from(code),
    };
    round(&paths, &policy, &record)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(list: &[&str]) -> (Result<Options, u8>, String, String) {
        let args: Vec<OsString> = list.iter().map(OsString::from).collect();
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let options = options(&args, &mut out, &mut err, Paths::system(Path::new("/c")));
        (
            options,
            String::from_utf8(out).unwrap(),
            String::from_utf8(err).unwrap(),
        )
    }

    #[test]
    fn the_unit_gives_none_and_the_places_are_the_ones_of_the_system() {
        let (paths, policy, record) = read(&[]).0.unwrap();
        assert_eq!(paths.key, PathBuf::from("/c/repokey"));
        assert_eq!(policy, PathBuf::from(POLICY));
        assert_eq!(record, PathBuf::from(MAINTAINED_FILE));
    }

    #[test]
    fn each_option_of_a_trial_moves_its_own_place() {
        let (paths, policy, record) = read(&[
            "--repository",
            "/r",
            "--key",
            "/k",
            "--pin",
            "/p",
            "--recovery",
            "/y",
            "--policy",
            "/l",
            "--record",
            "/d",
        ])
        .0
        .unwrap();
        assert_eq!(paths.repository, PathBuf::from("/r"));
        assert_eq!(paths.key, PathBuf::from("/k"));
        assert_eq!(paths.pin, PathBuf::from("/p"));
        assert_eq!(paths.recovery, PathBuf::from("/y"));
        assert_eq!(policy, PathBuf::from("/l"));
        assert_eq!(record, PathBuf::from("/d"));
    }

    #[test]
    fn the_last_value_wins_and_a_dash_is_part_of_a_value() {
        let (_, policy, _) = read(&["--policy", "/a", "--policy", "--b"]).0.unwrap();
        assert_eq!(policy, PathBuf::from("--b"));
    }

    #[test]
    fn the_help_and_the_version_end_with_zero() {
        let (options, out, err) = read(&["-h"]);
        assert_eq!(options.err(), Some(0));
        assert!(out.contains("--record FILE") && err.is_empty(), "{out}");
        let (options, out, _) = read(&["--version"]);
        assert_eq!(options.err(), Some(0));
        assert!(out.starts_with("sysdeck-backup-maintain "), "{out}");
    }

    #[test]
    fn what_is_not_an_option_of_this_program_ends_with_two() {
        for list in [
            &["--bogus"][..],
            &["--policy"],
            &["word"],
            &["--volumes", "/x"],
        ] {
            let (options, out, err) = read(list);
            assert_eq!(options.err(), Some(2), "{list:?}");
            assert!(out.is_empty());
            assert!(
                err.contains("Try 'sysdeck-backup-maintain --help'."),
                "{err}"
            );
        }
    }
}
