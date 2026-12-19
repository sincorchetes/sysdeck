//! `sysdeck-backup-capture [--repository F] [--key F] [--volumes F] [--mount-root D]` serves one
//! copy on the connection that systemd gives it as its standard input and output (`Accept=yes`).
//! The key is the credential `repokey` of the unit. The options are for a trial on a machine of
//! its own; the unit gives none.

use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use sysdeck_backup_capture::{
    Paths, RepoCopier, check_recovery, is_mount_point, open_repository, read_pin,
};
use sysdeck_backup_lvm::load_volumes;
use sysdeck_backup_wire::serve_capture;

/// The driver has this long to say what it wants.
const REQUEST_WAIT: Duration = Duration::from_secs(30);
/// The exit of a copy that was cancelled: the same as a process ended by `SIGTERM`.
const CANCELLED: i32 = 143;

fn options(args: &[String], mut paths: Paths) -> Result<Paths, &'static str> {
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let value = args.next().ok_or("an option needs a value")?;
        match arg.as_str() {
            "--repository" => paths.repository = value.into(),
            "--key" => paths.key = value.into(),
            "--pin" => paths.pin = value.into(),
            "--recovery" => paths.recovery = value.into(),
            "--volumes" => paths.volumes = value.into(),
            "--mount-root" => paths.mount_root = value.into(),
            _ => return Err("an option of this program"),
        }
    }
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
    let Ok(volumes) = load_volumes(&paths.volumes) else {
        eprintln!("the list of volumes cannot be read");
        return ExitCode::from(1);
    };
    let repo = match open_repository(paths) {
        Ok(repo) => repo,
        Err(why) => {
            eprintln!("not ready: {why:?}");
            return ExitCode::from(1);
        }
    };
    let pinned = match read_pin(paths) {
        Ok(pinned) => pinned,
        Err(why) => {
            eprintln!("not ready: {why:?}");
            return ExitCode::from(1);
        }
    };
    if let Err(why) = check_recovery(paths) {
        eprintln!("not ready: {why:?}");
        return ExitCode::from(1);
    }
    let mut copier = RepoCopier::new(
        repo,
        pinned,
        volumes,
        paths.mount_root.clone(),
        is_mount_point,
    );
    // A copy that the driver gave up cannot be stopped in the library: the process ends.
    let served = serve_capture(&stream, &mut copier, || std::process::exit(CANCELLED));
    if let Some(left) = copier.repository().unforgotten_snapshot() {
        eprintln!("snapshot {left} lost something and could not be forgotten: remove it");
    }
    match served {
        Ok(served) => {
            eprintln!("served: {served:?}");
            ExitCode::SUCCESS
        }
        Err(_) => ExitCode::from(1),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match options(&args, Paths::system(&credentials())) {
        Ok(paths) => serve(&paths),
        Err(why) => {
            eprintln!("sysdeck-backup-capture: {why}");
            ExitCode::from(2)
        }
    }
}
