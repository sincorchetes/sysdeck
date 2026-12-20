//! `sysdeck-backup-restorer [--repository F] [--key F] [--pin F] [--recovery F] [--restore-root D]`
//! serves one restore on the connection that systemd gives it as its standard input and output
//! (`Accept=yes`): the line `restore ...` is answered when the folder is in the place of the person, or
//! with the word of why not. It holds `CAP_CHOWN` and nothing else (`docs/design/backups.md`).
//!
//! The key is the credential `repokey` of the unit. The options are for a trial on a machine of its own.

use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use sysdeck_backup_capture::{LazyRestorer, Paths, People};
use sysdeck_backup_wire::serve_restore;

/// The other end has this long to say what it wants.
const REQUEST_WAIT: Duration = Duration::from_secs(30);
/// The exit of a restore that was cancelled: the same as a process ended by `SIGTERM`.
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
            "--restore-root" => paths.restore_root = value.into(),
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
    let mut class = LazyRestorer::new(paths.clone(), People::of_the_system());
    // A restore that the other end gave up cannot be stopped in the middle of the writer: the process
    // ends, and the next one takes what it left.
    let served = serve_restore(&stream, &mut class, || std::process::exit(CANCELLED));
    match served {
        Ok(served) if class.unready.is_none() => {
            eprintln!("served: {served:?}");
            ExitCode::SUCCESS
        }
        _ => ExitCode::from(1),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match options(&args, Paths::system(&credentials())) {
        Ok(paths) => serve(&paths),
        Err(why) => {
            eprintln!("sysdeck-backup-restorer: {why}");
            ExitCode::from(2)
        }
    }
}
