//! A probe for the VM test of the capture class (`nix/tests/backups-capture-battery.nix`): the
//! library as the class will run it, one command at a time, saying what it did in lines that a
//! test can read. It is not the service and no unit runs it; it exists to measure.
//!
//!   probe init     <repo> <password-file>
//!   probe backup   <repo> <password-file> <source> [<recorded-path>]
//!   probe snapshots <repo> <password-file>
//!   probe check    <repo> <password-file> [<percent>]
//!
//! `backup` also says how long it took and the most memory the process ever held (`VmHWM`), and
//! what the library said while it worked: it warns and goes on when it cannot read a file.

use std::fs;
use std::process::ExitCode;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Instant;

use sysdeck_backup_repo::{
    BackupSpec, CheckScope, Password, RepoPath, Repository, RusticRepository, SourceRoot, sanitize,
};

/// What the library says while it works. The text may hold a name from the disk, so it is cleaned.
/// The library's own warnings (`rustic_*`), the ones of anything else it uses, and the noise of the
/// time zone library (a machine with no zone says so at every call) are counted apart.
struct Heard {
    rustic_warnings: AtomicU32,
    rustic_errors: AtomicU32,
    other: AtomicU32,
    noise: AtomicU32,
}

static HEARD: Heard = Heard {
    rustic_warnings: AtomicU32::new(0),
    rustic_errors: AtomicU32::new(0),
    other: AtomicU32::new(0),
    noise: AtomicU32::new(0),
};

/// At most this many lines are printed, so that a flood of one thing does not hide the rest.
const PRINTED: u32 = 12;

impl log::Log for Heard {
    fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
        metadata.level() <= log::Level::Warn
    }

    fn log(&self, record: &log::Record<'_>) {
        let target = record.target();
        let (count, word) = if target.starts_with("jiff") {
            (&self.noise, "NOISE")
        } else if target.starts_with("rustic") && record.level() == log::Level::Error {
            (&self.rustic_errors, "RUSTIC-ERROR")
        } else if target.starts_with("rustic") {
            (&self.rustic_warnings, "RUSTIC-WARN")
        } else {
            (&self.other, "OTHER")
        };
        let before = count.fetch_add(1, Ordering::Relaxed);
        if word != "NOISE" && before < PRINTED {
            let text = sanitize(&record.args().to_string());
            let text: String = text.chars().take(240).collect();
            println!("LOG {word} {target}: {text}");
        }
    }

    fn flush(&self) {}
}

fn listen() {
    if log::set_logger(&HEARD).is_ok() {
        log::set_max_level(log::LevelFilter::Warn);
    }
}

fn heard() -> String {
    let get = |c: &AtomicU32| c.load(Ordering::Relaxed);
    format!(
        "LOGGED rustic_warnings={} rustic_errors={} other={} noise={}",
        get(&HEARD.rustic_warnings),
        get(&HEARD.rustic_errors),
        get(&HEARD.other),
        get(&HEARD.noise)
    )
}
fn password(path: &str) -> Result<Password, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("password file: {e}"))?;
    Password::new(text.trim_end_matches('\n').to_owned()).map_err(|e| e.to_string())
}

/// The most memory this process has held, in KiB, from the kernel.
fn peak_kib() -> u64 {
    fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|status| {
            status
                .lines()
                .find_map(|l| l.strip_prefix("VmHWM:"))
                .and_then(|v| v.split_whitespace().next().map(str::to_owned))
        })
        .and_then(|v| v.parse().ok())
        .unwrap_or(0)
}

fn backup(repo: &RepoPath, word: &Password, args: &[String]) -> Result<(), String> {
    let arg = |n: usize| args.get(n).map(String::as_str).ok_or("missing argument");
    let mut repository = RusticRepository::open(repo, word).map_err(|e| e.to_string())?;
    let source = SourceRoot::new(arg(3)?).map_err(|e| e.to_string())?;
    let mut spec = BackupSpec::new(source);
    if let Ok(recorded) = arg(4) {
        spec = spec.stored_as(SourceRoot::new(recorded).map_err(|e| e.to_string())?);
    }
    let started = Instant::now();
    let saved = repository.backup(&spec).map_err(|e| e.to_string())?;
    println!("SNAPSHOT {} paths={:?}", saved.id, saved.paths);
    println!("MILLIS {}", started.elapsed().as_millis());
    println!("PEAK_KIB {}", peak_kib());
    println!("{}", heard());
    Ok(())
}

fn run(args: &[String]) -> Result<(), String> {
    let arg = |n: usize| args.get(n).map(String::as_str).ok_or("missing argument");
    let repo = RepoPath::new(arg(1)?).map_err(|e| e.to_string())?;
    let word = password(arg(2)?)?;
    match args.first().map(String::as_str) {
        Some("init") => {
            RusticRepository::init(&repo, &word).map_err(|e| e.to_string())?;
            println!("INIT ok");
        }
        Some("backup") => backup(&repo, &word, args)?,
        Some("snapshots") => {
            let repository = RusticRepository::open(&repo, &word).map_err(|e| e.to_string())?;
            let all = repository.snapshots().map_err(|e| e.to_string())?;
            println!("COUNT {}", all.len());
            for snapshot in all {
                println!("SNAPSHOT {} paths={:?}", snapshot.id, snapshot.paths);
            }
        }
        Some("check") => {
            let repository = RusticRepository::open(&repo, &word).map_err(|e| e.to_string())?;
            let scope = match arg(3) {
                Ok(percent) => {
                    let percent = percent.parse().map_err(|_| "a percent")?;
                    CheckScope::read_data(percent).map_err(|e| e.to_string())?
                }
                Err(_) => CheckScope::Structure,
            };
            let report = repository.check(scope).map_err(|e| e.to_string())?;
            println!(
                "CHECK errors={} warnings={}",
                report.errors, report.warnings
            );
            println!("PEAK_KIB {}", peak_kib());
        }
        _ => return Err("init | backup | snapshots | check".to_owned()),
    }
    Ok(())
}

fn main() -> ExitCode {
    listen();
    let args = match sysdeck_cli::minimal(
        "sysdeck-backup-repo-probe",
        "A probe for the VM test of the capture class: the library as the class will run it, one command at a time. It is not the service.",
        "init REPO PASSWORD-FILE | backup REPO PASSWORD-FILE SOURCE [PATH] | snapshots REPO PASSWORD-FILE | check REPO PASSWORD-FILE [PERCENT]",
    ) {
        Ok(args) => args,
        Err(code) => return ExitCode::from(code),
    };
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            println!("ERROR {why}");
            println!("{}", heard());
            ExitCode::from(1)
        }
    }
}
