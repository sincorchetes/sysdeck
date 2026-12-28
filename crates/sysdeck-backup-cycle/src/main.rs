//! `sysdeck-backup-cycle [options]` serves one request on the connection that systemd gives it as
//! its standard input and output (`Accept=yes`): a run, or the sweep that the front service asks
//! for, which it answers with counts. `sysdeck-backup-cycle sweep [options]` sweeps and ends, which
//! is what `ExecStopPost=` of the unit does. The command line is read in `cli`.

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
use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::process::ExitCode;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use sysdeck_backup_cycle::{
    Paths, Trial, btrfs_summary, cli, fresh_run, run_cycle, succeeded, summary, sweep, sweep_btrfs,
    sweep_zfs, swept, zfs_summary,
};
use sysdeck_backup_wire::{
    Beginning, CaptureRequest, Counts, CycleAsk, Refusal, SocketCapture, Swept, UnixDial, read_line,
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

fn say(mut stream: &UnixStream, line: &str) {
    let _ = std::io::Write::write_all(&mut stream, line.as_bytes());
}

/// The sweep that was asked for on the connection: the counts go to who asked, and to the journal.
fn asked_sweep(paths: &Paths, stream: &UnixStream) -> ExitCode {
    let counts = swept(paths).and_then(|line| Counts::new(&line));
    match &counts {
        Some(counts) => eprintln!("sweep asked: {}", counts.as_str()),
        None => eprintln!("sweep asked: it could not be made"),
    }
    let done = counts.is_some();
    say(stream, &counts.map_or(Swept::Failed, Swept::Did).encode());
    if done {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}

fn serve(paths: &Paths, capture: Option<&Path>) -> ExitCode {
    let Ok(owned) = std::io::stdin().as_fd().try_clone_to_owned() else {
        return ExitCode::from(2);
    };
    let stream = UnixStream::from(owned);
    if stream.set_read_timeout(Some(REQUEST_WAIT)).is_err() {
        return ExitCode::from(2);
    }
    let request = match read_line(&stream).and_then(|line| CycleAsk::decode(&line)) {
        Ok(CycleAsk::Run(request)) => request,
        Ok(CycleAsk::Sweep) => return asked_sweep(paths, &stream),
        Err(_) => {
            say(&stream, &Beginning::Not(Refusal::Refused).encode());
            eprintln!("refused: not a request of the run");
            return ExitCode::from(1);
        }
    };
    let Some(run) = fresh_run() else {
        say(&stream, &Beginning::Not(Refusal::Failed).encode());
        return ExitCode::from(1);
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
