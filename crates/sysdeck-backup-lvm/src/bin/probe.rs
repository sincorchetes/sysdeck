//! A probe for the VM test of the runner (`nix/tests/backups-lvm.nix`): it drives the real commands
//! with a stand-in for the copy, so that a run can be seen to go through, stalled, killed and
//! swept. It is not the service: the service and its units are a later step.
//!
//!   probe pin    <vg> <lv>            print the uuid of a volume
//!   probe run    <vg> <lv> [options]  one whole run
//!   probe sweep  [options]            one sweep
//!
//! Options: `--bin-dir D` (where lvm, mount and the rest are), `--state-dir D`, `--mount-root D`, `--run-id HEX`,
//! `--copy-to D` (what the stand-in copies the snapshot into), `--stall-ms N` (it then keeps the
//! snapshot mounted and watched for N ms, saying `STALLED`), `--floor-mib N` (the smallest
//! classic snapshot), `--verbose` (what the commands say on their error output).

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

use std::fs::DirBuilder;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use sysdeck_backup_proc::ToolDirs;

use sysdeck_backup_lvm::{Exec, FileJournal, FlockLiveness, LvmRunner, RunLock};
use sysdeck_backup_snap::{
    Capture, Config, Copied, CopyFailure, Cycle, Limits, LvmName, RunId, State, Sweeper,
};

struct Options {
    bin_dir: PathBuf,
    state_dir: PathBuf,
    mount_root: Option<PathBuf>,
    run_id: Option<RunId>,
    copy_to: Option<PathBuf>,
    stall: Duration,
    floor_mib: Option<u64>,
    verbose: bool,
    rest: Vec<String>,
}

fn options(args: Vec<String>) -> Result<Options, String> {
    let mut options = Options {
        bin_dir: PathBuf::from("/run/current-system/sw/bin"),
        state_dir: PathBuf::from("/run/sysdeck-backup"),
        mount_root: None,
        run_id: None,
        copy_to: None,
        stall: Duration::ZERO,
        floor_mib: None,
        verbose: false,
        rest: Vec::new(),
    };
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        let mut value = |name: &str| args.next().ok_or(format!("{name} needs a value"));
        match arg.as_str() {
            "--bin-dir" => options.bin_dir = value("--bin-dir")?.into(),
            "--state-dir" => options.state_dir = value("--state-dir")?.into(),
            "--mount-root" => options.mount_root = Some(value("--mount-root")?.into()),
            "--run-id" => {
                options.run_id = Some(RunId::parse(&value("--run-id")?).map_err(|e| e.to_string())?)
            }
            "--copy-to" => options.copy_to = Some(value("--copy-to")?.into()),
            "--stall-ms" => {
                let ms = value("--stall-ms")?.parse().map_err(|_| "a number")?;
                options.stall = Duration::from_millis(ms);
            }
            "--floor-mib" => {
                options.floor_mib = Some(value("--floor-mib")?.parse().map_err(|_| "a number")?)
            }
            "--verbose" => options.verbose = true,
            _ => options.rest.push(arg),
        }
    }
    Ok(options)
}

/// The stand-in for the copy: `cp -a` of the snapshot, then watched for as long as asked.
struct ProbeCapture {
    exec: Exec,
    copy_to: Option<PathBuf>,
    stall: Duration,
}

impl Capture for ProbeCapture {
    fn copy(
        &mut self,
        from: &Path,
        go_on: &mut dyn FnMut() -> bool,
    ) -> Result<Copied, CopyFailure> {
        println!("MOUNTED {}", from.display());
        if let Some(to) = &self.copy_to {
            let source = format!("{}/.", from.display());
            let ok = self.exec.run("cp", &["-a", &source, &to.to_string_lossy()]);
            if !ok.is_ok_and(|out| out.ok) {
                return Err(CopyFailure::Failed);
            }
        }
        println!("STALLED");
        let started = Instant::now();
        while started.elapsed() < self.stall {
            if !go_on() {
                return Err(CopyFailure::Stopped);
            }
            thread::sleep(Duration::from_millis(100));
        }
        Ok(Copied::Nothing)
    }
}

fn exec(options: &Options, deadline: u64) -> Exec {
    let exec = Exec::new(
        &ToolDirs::one(&options.bin_dir),
        Duration::from_secs(deadline),
    );
    if options.verbose {
        exec.showing_errors()
    } else {
        exec
    }
}

fn config(options: &Options) -> Result<Config, String> {
    let root = mount_root(options);
    for dir in [&options.state_dir, &root] {
        match DirBuilder::new().mode(0o700).create(dir) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(format!("{}: {error}", dir.display())),
        }
    }
    let mut limits = Limits::default();
    if let Some(mib) = options.floor_mib {
        limits.classic_floor = mib << 20;
    }
    Ok(Config {
        run_dir: root,
        limits,
    })
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn run(options: Options) -> Result<bool, String> {
    let [vg, lv] = &options.rest[..] else {
        return Err("run <vg> <lv>".into());
    };
    let (vg, lv) = (
        LvmName::new(vg).map_err(|e| e.to_string())?,
        LvmName::new(lv).map_err(|e| e.to_string())?,
    );
    let config = config(&options)?;
    let mut runner = LvmRunner::new(exec(&options, 60), &config.run_dir);
    let pin = runner.resolve(&vg, &lv).map_err(|e| e.to_string())?;
    let run = options
        .run_id
        .unwrap_or_else(|| RunId::new(u64::from(std::process::id()) << 20 | now() & 0xfffff));
    // Before anything: the run is alive for as long as this lock is held.
    let lock = RunLock::take(&options.state_dir, run).map_err(|e| e.to_string())?;
    let mut journal = FileJournal::new(&options.state_dir, &config.run_dir);
    let mut capture = ProbeCapture {
        exec: exec(&options, 600),
        copy_to: options.copy_to.clone(),
        stall: options.stall,
    };
    let request = sysdeck_backup_snap::Request {
        pin,
        run,
        now: now(),
    };
    let report = Cycle {
        config: &config,
        runner: &mut runner,
        journal: &mut journal,
        capture: &mut capture,
    }
    .run(&request);
    lock.release();
    println!("END {:?}", report.end);
    println!("CAUSE {:?}", report.cause);
    println!("LEFT {:?}", report.left);
    println!("WARNED {:?}", report.warned);
    Ok(report.end == State::Done)
}

fn sweep(options: Options) -> Result<bool, String> {
    let config = config(&options)?;
    let mut runner = LvmRunner::new(exec(&options, 60), &config.run_dir);
    let mut journal = FileJournal::new(&options.state_dir, &config.run_dir);
    let mut live = FlockLiveness::new(&options.state_dir);
    let report = Sweeper {
        config: &config,
        runner: &mut runner,
        journal: &mut journal,
        live: &mut live,
    }
    .sweep()
    .map_err(|e| format!("{e:?}"))?;
    println!("REMOVED {}", report.removed.len());
    println!("UNMOUNTED {}", report.unmounted.len());
    println!("KEPT {:?}", report.kept);
    println!("FAILED {:?}", report.failed);
    println!("LOOKALIKES {:?}", report.lookalikes);
    println!("JOURNALS {}", report.journals_cleared);
    Ok(report.is_clean())
}

fn main() -> ExitCode {
    let mut args = match sysdeck_cli::minimal(
        "sysdeck-backup-lvm-probe",
        "A probe for the VM test of the LVM backups: it drives the real commands with a stand-in for the copy. It is not the service.",
        "pin VG LV | run VG LV [OPTIONS] | sweep [OPTIONS]",
    ) {
        Ok(args) => args,
        Err(code) => return ExitCode::from(code),
    };
    if args.is_empty() {
        eprintln!("pin <vg> <lv> | run <vg> <lv> [options] | sweep [options]");
        return ExitCode::from(2);
    }
    let command = args.remove(0);
    let result = options(args).and_then(|options| match command.as_str() {
        "pin" => pin(options),
        "run" => run(options),
        "sweep" => sweep(options),
        _ => Err("unknown command".into()),
    });
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(message) => {
            eprintln!("ERROR {message}");
            ExitCode::from(2)
        }
    }
}

fn pin(options: Options) -> Result<bool, String> {
    let [vg, lv] = &options.rest[..] else {
        return Err("pin <vg> <lv>".into());
    };
    let (vg, lv) = (
        LvmName::new(vg).map_err(|e| e.to_string())?,
        LvmName::new(lv).map_err(|e| e.to_string())?,
    );
    let runner = LvmRunner::new(exec(&options, 60), &mount_root(&options));
    let at = runner.resolve(&vg, &lv).map_err(|e| e.to_string())?;
    println!("{}", at.uuid);
    Ok(true)
}

/// Where the snapshots are mounted: a folder only root may enter. It is not under the state
/// folder when that one belongs to another user (the VM test of the sandbox found that a root
/// with only `CAP_SYS_ADMIN` cannot enter a folder of another user with mode 0700).
fn mount_root(options: &Options) -> PathBuf {
    options
        .mount_root
        .clone()
        .unwrap_or_else(|| options.state_dir.join("mnt"))
}
