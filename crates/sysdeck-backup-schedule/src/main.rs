//! `sysdeck-backup-schedule [options]`: one pass of the calendar, which the timer starts every
//! hour. It ends 0 when nothing failed (a disk that is away and a copy that is not due are not
//! failures), 1 when something did, and 2 when it could not begin: the list of volumes or the
//! profile cannot be read. Options, for a trial on a machine of its own: `--volumes`, `--history`,
//! `--profile`, `--capture`, `--cycle`.

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

use sysdeck_backup_cycle::Paths;
use sysdeck_backup_schedule::{CAPTURE_SOCKET, CaptureSocket, CycleSocket, PROFILE_FILE, pass};
use sysdeck_backup_state::load_profile;

struct Options {
    volumes: PathBuf,
    history: PathBuf,
    profile: PathBuf,
    capture: PathBuf,
    cycle: PathBuf,
}

fn options(args: &[String]) -> Result<Options, &'static str> {
    let system = Paths::system();
    let mut chosen = Options {
        volumes: system.volumes,
        history: system.history,
        profile: PROFILE_FILE.into(),
        capture: CAPTURE_SOCKET.into(),
        cycle: system.cycle_socket,
    };
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let value = args.next().ok_or("an option needs a value")?;
        match arg.as_str() {
            "--volumes" => chosen.volumes = value.into(),
            "--history" => chosen.history = value.into(),
            "--profile" => chosen.profile = value.into(),
            "--capture" => chosen.capture = value.into(),
            "--cycle" => chosen.cycle = value.into(),
            _ => return Err("an option of this program"),
        }
    }
    Ok(chosen)
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let chosen = match options(&args) {
        Ok(chosen) => chosen,
        Err(why) => {
            eprintln!("sysdeck-backup-schedule: {why}");
            return ExitCode::from(2);
        }
    };
    let Ok(volumes) = sysdeck_backup_lvm::load_volumes(&chosen.volumes) else {
        eprintln!("the list of volumes cannot be read: nothing is scheduled");
        return ExitCode::from(2);
    };
    let profile = match load_profile(&chosen.profile) {
        Ok(profile) => profile,
        Err(why) => {
            eprintln!("the profile cannot be used ({why}): nothing is scheduled");
            return ExitCode::from(2);
        }
    };
    let summary = pass(
        &volumes,
        &profile,
        &chosen.history,
        &mut now,
        &mut CaptureSocket::new(chosen.capture),
        &mut CycleSocket::new(chosen.cycle),
    );
    eprintln!(
        "pass: {} not due, {} done, {} offline, {} busy, {} failed",
        summary.not_due, summary.done, summary.offline, summary.busy, summary.failed
    );
    if summary.is_clean() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}
