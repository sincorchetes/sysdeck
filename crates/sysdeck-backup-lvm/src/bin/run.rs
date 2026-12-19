//! `sysdeck-backup-run <class> [--bin-dir D] [--mount-root D]`: one class of the backups, serving
//! the one connection that systemd gives it as its standard input and output (`Accept=yes`), and
//! then ending. `class` is `snapshot` or `mount`; each serves only the verbs of its job, whatever
//! it is asked, so the unit of one cannot be made to do the other's work (see
//! `docs/design/backups.md`, "The wire of the classes"). It holds no capability of its own: the
//! unit gives `CAP_SYS_ADMIN`.

use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use sysdeck_backup_lvm::{Exec, LvmRunner};
use sysdeck_backup_wire::{Class, Served, serve};

/// A client that does not finish its request in this time is let go.
const REQUEST_WAIT: Duration = Duration::from_secs(30);
/// Each command of LVM or mount has this long.
const COMMAND_WAIT: Duration = Duration::from_secs(60);

struct Options {
    class: Class,
    bin_dir: PathBuf,
    mount_root: PathBuf,
}

fn options(args: Vec<String>) -> Result<Options, &'static str> {
    let mut args = args.into_iter();
    let class = args
        .next()
        .and_then(|name| Class::parse(&name))
        .ok_or("the class is snapshot or mount")?;
    let mut options = Options {
        class,
        bin_dir: PathBuf::from("/run/current-system/sw/bin"),
        mount_root: PathBuf::from("/run/sysdeck-backup-mnt"),
    };
    while let Some(arg) = args.next() {
        let value = args.next().ok_or("an option needs a value")?;
        match arg.as_str() {
            "--bin-dir" => options.bin_dir = value.into(),
            "--mount-root" => options.mount_root = value.into(),
            _ => return Err("an option of this program"),
        }
    }
    Ok(options)
}

/// The connection, from the descriptor that systemd gave as standard input.
fn connection() -> std::io::Result<UnixStream> {
    let stream = UnixStream::from(std::io::stdin().as_fd().try_clone_to_owned()?);
    stream.set_read_timeout(Some(REQUEST_WAIT))?;
    stream.set_write_timeout(Some(REQUEST_WAIT))?;
    Ok(stream)
}

fn main() -> ExitCode {
    let options = match options(std::env::args().skip(1).collect()) {
        Ok(options) => options,
        Err(why) => {
            eprintln!("sysdeck-backup-run: {why}");
            return ExitCode::from(2);
        }
    };
    let stream = match connection() {
        Ok(stream) => stream,
        Err(error) => {
            eprintln!(
                "sysdeck-backup-run: no connection on standard input ({})",
                error.kind()
            );
            return ExitCode::from(2);
        }
    };
    let mut runner = LvmRunner::new(
        Exec::new(&options.bin_dir, COMMAND_WAIT),
        &options.mount_root,
    );
    // What is said to the journal is the verb and the reason, never a value from the request.
    match serve(options.class, &stream, &stream, &mut runner) {
        Ok(Served::Done(verb)) => {
            eprintln!("served {verb}");
            ExitCode::SUCCESS
        }
        Ok(Served::Refused(why)) => {
            eprintln!("refused: {why}");
            ExitCode::from(1)
        }
        Err(error) => {
            eprintln!("the connection failed ({})", error.kind());
            ExitCode::from(1)
        }
    }
}
