//! `sysdeck-backup-cycle [options]` serves one run on the connection that systemd gives it as its
//! standard input and output (`Accept=yes`); `sysdeck-backup-cycle sweep [options]` sweeps and
//! ends, which is what `ExecStopPost=` of the unit does. The command line is read in `cli`.

use std::ffi::OsString;
use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::process::ExitCode;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use sysdeck_backup_cycle::{
    Paths, Trial, btrfs_summary, cli, fresh_run, run_cycle, succeeded, summary, sweep, sweep_btrfs,
    sweep_zfs, zfs_summary,
};
use sysdeck_backup_wire::{
    Beginning, CaptureRequest, CycleRequest, Refusal, SocketCapture, UnixDial, read_line,
};

/// The other end has this long to say what it wants.
const REQUEST_WAIT: Duration = Duration::from_secs(30);
/// How often the run asks the space of the snapshot while the copy goes on.
const COPY_TURN: Duration = Duration::from_secs(1);
/// The copy is given up after this; the unit of the copy ends it a little before.
const COPY_LIMIT: Duration = Duration::from_secs(12 * 3600 + 1800);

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
    let (request, run) = match (request, fresh_run()) {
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
    // And the subvolumes, the same way. The sweep has an id of its own for its lock.
    let btrfs = match sweep_btrfs(paths, fresh_run) {
        Ok(Some(report)) => {
            eprintln!("sweep: {}", btrfs_summary(&report));
            report.is_clean()
        }
        Ok(None) => true,
        Err(why) => {
            eprintln!("sweep: no subvolume was read ({why:?})");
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
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let line = match cli::read(
        &args,
        &mut std::io::stdout().lock(),
        &mut std::io::stderr().lock(),
        Paths::system(),
    ) {
        Ok(line) => line,
        Err(code) => return ExitCode::from(code),
    };
    if line.sweeping {
        sweeping(&line.paths)
    } else {
        serve(&line.paths, line.capture.as_deref())
    }
}
