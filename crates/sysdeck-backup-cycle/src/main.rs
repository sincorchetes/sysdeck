//! `sysdeck-backup-cycle [options]` serves one run on the connection that systemd gives it as its
//! standard input and output (`Accept=yes`); `sysdeck-backup-cycle sweep [options]` sweeps and
//! ends, which is what `ExecStopPost=` of the unit does. Options, for a trial on a machine of its
//! own: `--state-dir`, `--mount-root`, `--snapshot-socket`, `--mount-socket`, `--zfs-snapshot-socket`,
//! `--zfs-mount-socket`, `--btrfs-snapshot-socket`, `--btrfs-mount-socket`, `--history`, `--volumes`.

use std::fs::File;
use std::io::Read;
use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use sysdeck_backup_cycle::{
    Paths, Trial, btrfs_summary, run_cycle, succeeded, summary, sweep, sweep_btrfs, sweep_zfs,
    zfs_summary,
};
use sysdeck_backup_snap::RunId;
use sysdeck_backup_wire::{
    Beginning, CaptureRequest, CycleRequest, Refusal, SocketCapture, UnixDial, read_line,
};

/// The other end has this long to say what it wants.
const REQUEST_WAIT: Duration = Duration::from_secs(30);
/// How often the run asks the space of the snapshot while the copy goes on.
const COPY_TURN: Duration = Duration::from_secs(1);
/// The copy is given up after this; the unit of the copy ends it a little before.
const COPY_LIMIT: Duration = Duration::from_secs(12 * 3600 + 1800);

/// The paths, and the socket of the class that copies: without it a run is a trial.
fn options(args: &[String], mut paths: Paths) -> Result<(Paths, Option<PathBuf>), &'static str> {
    let mut capture = None;
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let value = args.next().ok_or("an option needs a value")?;
        match arg.as_str() {
            "--state-dir" => paths.state_dir = value.into(),
            "--mount-root" => paths.mount_root = value.into(),
            "--snapshot-socket" => paths.snapshot_socket = value.into(),
            "--mount-socket" => paths.mount_socket = value.into(),
            "--zfs-snapshot-socket" => paths.zfs_snapshot_socket = value.into(),
            "--zfs-mount-socket" => paths.zfs_mount_socket = value.into(),
            "--btrfs-snapshot-socket" => paths.btrfs_snapshot_socket = value.into(),
            "--btrfs-mount-socket" => paths.btrfs_mount_socket = value.into(),
            "--history" => paths.history = value.into(),
            "--volumes" => paths.volumes = value.into(),
            "--capture" => capture = Some(PathBuf::from(value)),
            _ => return Err("an option of this program"),
        }
    }
    Ok((paths, capture))
}

/// The id of a run: eight bytes from the system, so that nobody has a say in it.
fn new_run() -> Option<RunId> {
    let mut bytes = [0u8; 8];
    File::open("/dev/urandom")
        .ok()?
        .read_exact(&mut bytes)
        .ok()?;
    Some(RunId::new(u64::from_le_bytes(bytes)))
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn serve(paths: &Paths, capture: Option<&Path>) -> ExitCode {
    let Ok(owned) = std::io::stdin().as_fd().try_clone_to_owned() else {
        return ExitCode::from(2);
    };
    let stream = UnixStream::from(owned);
    if stream.set_read_timeout(Some(REQUEST_WAIT)).is_err() {
        return ExitCode::from(2);
    }
    let request = read_line(&stream).and_then(|line| CycleRequest::decode(&line));
    let (request, run) = match (request, new_run()) {
        (Ok(request), Some(run)) => (request, run),
        (Err(_), _) => {
            let _ = std::io::Write::write_all(
                &mut &stream,
                Beginning::Not(Refusal::Refused).encode().as_bytes(),
            );
            eprintln!("refused: not a request of the run");
            return ExitCode::from(1);
        }
        (_, None) => {
            let _ = std::io::Write::write_all(
                &mut &stream,
                Beginning::Not(Refusal::Failed).encode().as_bytes(),
            );
            return ExitCode::from(1);
        }
    };
    // The run is long and the other end may be gone: it has no deadline to answer.
    let _ = stream.set_read_timeout(None);
    let report = match capture {
        Some(socket) => {
            let ask = CaptureRequest {
                run,
                source: request.source.clone(),
            };
            let mut copy = SocketCapture::new(UnixDial::new(socket), ask, COPY_TURN, COPY_LIMIT);
            run_cycle(paths, &request, run, now(), &stream, &mut copy)
        }
        None => run_cycle(paths, &request, run, now(), &stream, &mut Trial),
    };
    match &report {
        Some(report) => eprintln!(
            "run {run} ended {:?}, cause {:?}, left {}",
            report.end, report.cause, report.left
        ),
        None => eprintln!("run {run} did not begin"),
    }
    if succeeded(&report) {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}

fn sweeping(paths: &Paths) -> ExitCode {
    let lvm = match sweep(paths) {
        Ok(report) => {
            eprintln!("sweep: {}", summary(&report));
            report.is_clean()
        }
        Err(why) => {
            eprintln!("sweep: nothing was touched ({why:?})");
            false
        }
    };
    // The datasets are swept whether or not the volumes were: they are different things.
    let zfs = match sweep_zfs(paths) {
        Ok(Some(report)) => {
            eprintln!("sweep: {}", zfs_summary(&report));
            report.is_clean()
        }
        Ok(None) => true,
        Err(why) => {
            eprintln!("sweep: no dataset was read ({why:?})");
            false
        }
    };
    // And the subvolumes, the same way. The sweep needs an id of its own for its lock.
    let btrfs = match new_run().map(|guard| sweep_btrfs(paths, guard)) {
        Some(Ok(Some(report))) => {
            eprintln!("sweep: {}", btrfs_summary(&report));
            report.is_clean()
        }
        Some(Ok(None)) => true,
        Some(Err(why)) => {
            eprintln!("sweep: no subvolume was read ({why:?})");
            false
        }
        None => {
            eprintln!("sweep: no id for the sweep of the subvolumes");
            false
        }
    };
    if lvm && zfs && btrfs {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (sweeping_it, rest) = match args.first().map(String::as_str) {
        Some("sweep") => (true, &args[1..]),
        _ => (false, &args[..]),
    };
    let (paths, capture) = match options(rest, Paths::system()) {
        Ok(chosen) => chosen,
        Err(why) => {
            eprintln!("sysdeck-backup-cycle: {why}");
            return ExitCode::from(2);
        }
    };
    if sweeping_it {
        sweeping(&paths)
    } else {
        serve(&paths, capture.as_deref())
    }
}
