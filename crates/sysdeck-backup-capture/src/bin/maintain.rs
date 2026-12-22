//! `sysdeck-backup-maintain [--repository F] [--key F] [--pin F] [--policy F]`: one round of
//! maintenance on the repository, as the user of the class that copies, with no capability: it
//! settles the snapshots of copies that lost something, forgets what the policy says, prunes what
//! no snapshot uses and what a cut copy left, and checks. It ends 0 when all went well, 75 when a
//! run that holds the repository stopped it (try again later) and 1 when somebody should look.
//! What it says is counts and names of steps, never a name from the repository.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

use sysdeck_backup_capture::{
    Outcome, Paths, Report, Step, check_recovery, destination_failing, load_policy, maintain,
    open_repository, read_pin,
};
use sysdeck_backup_repo::{RepoError, RepoPin, Repository};
use sysdeck_backup_state::{How, MAINTAINED_FILE, Maintained, Verdict, write_maintained};

const POLICY: &str = "/etc/sysdeck/backup-retention";

/// `EX_TEMPFAIL`: the repository was held, and the next round will do it.
const LATER: u8 = 75;

type Options = (Paths, PathBuf, PathBuf);

fn options(args: &[String], mut paths: Paths) -> Result<Options, &'static str> {
    let mut policy = PathBuf::from(POLICY);
    let mut record = PathBuf::from(MAINTAINED_FILE);
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let value = args.next().ok_or("an option needs a value")?;
        match arg.as_str() {
            "--repository" => paths.repository = value.into(),
            "--key" => paths.key = value.into(),
            "--pin" => paths.pin = value.into(),
            "--recovery" => paths.recovery = value.into(),
            "--policy" => policy = value.into(),
            "--record" => record = value.into(),
            _ => return Err("an option of this program"),
        }
    }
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
    let args: Vec<String> = std::env::args().skip(1).collect();
    match options(&args, Paths::system(&credentials())) {
        Ok((paths, policy, record)) => round(&paths, &policy, &record),
        Err(why) => {
            eprintln!("sysdeck-backup-maintain: {why}");
            ExitCode::from(2)
        }
    }
}
