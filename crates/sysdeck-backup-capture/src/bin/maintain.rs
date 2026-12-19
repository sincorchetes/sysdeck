//! `sysdeck-backup-maintain [--repository F] [--key F] [--pin F] [--policy F]`: one round of
//! maintenance on the repository, as the user of the class that copies, with no capability: it
//! settles the snapshots of copies that lost something, forgets what the policy says, prunes what
//! no snapshot uses and what a cut copy left, and checks. It ends 0 when all went well, 75 when a
//! run that holds the repository stopped it (try again later) and 1 when somebody should look.
//! What it says is counts and names of steps, never a name from the repository.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use sysdeck_backup_capture::{
    Outcome, Paths, Report, Step, check_recovery, load_policy, maintain, open_repository, read_pin,
};
use sysdeck_backup_repo::{RepoPin, Repository};

const POLICY: &str = "/etc/sysdeck/backup-retention";
/// `EX_TEMPFAIL`: the repository was held, and the next round will do it.
const LATER: u8 = 75;

fn options(args: &[String], mut paths: Paths) -> Result<(Paths, PathBuf), &'static str> {
    let mut policy = PathBuf::from(POLICY);
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let value = args.next().ok_or("an option needs a value")?;
        match arg.as_str() {
            "--repository" => paths.repository = value.into(),
            "--key" => paths.key = value.into(),
            "--pin" => paths.pin = value.into(),
            "--recovery" => paths.recovery = value.into(),
            "--policy" => policy = value.into(),
            _ => return Err("an option of this program"),
        }
    }
    Ok((paths, policy))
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
}

fn round(paths: &Paths, policy: &Path) -> ExitCode {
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
            match done.outcome() {
                Outcome::Well => ExitCode::SUCCESS,
                Outcome::Later => ExitCode::from(LATER),
                Outcome::Attention => ExitCode::from(1),
            }
        }
        Err(why) => {
            eprintln!("failed: {why}");
            ExitCode::from(1)
        }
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
        Ok((paths, policy)) => round(&paths, &policy),
        Err(why) => {
            eprintln!("sysdeck-backup-maintain: {why}");
            ExitCode::from(2)
        }
    }
}
