//! `sysdeck-backup-run <class> [--bin-dir D] [--mount-root D] [--volumes F]`: one class of the backups, serving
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

use sysdeck_backup_lvm::{Allowed, Exec, LvmRunner, load_volumes};
use sysdeck_backup_wire::{Class, Served, serve};

/// A client that does not finish its request in this time is let go.
const REQUEST_WAIT: Duration = Duration::from_secs(30);
/// Each command of LVM or mount has this long.
const COMMAND_WAIT: Duration = Duration::from_secs(60);

struct Options {
    class: Class,
    bin_dir: PathBuf,
    mount_root: PathBuf,
    volumes: Option<PathBuf>,
}

fn options(args: Vec<String>) -> Result<Options, &'static str> {
    let mut args = args.into_iter();
    let class = args
        .next()
        .and_then(|name| Class::parse(&name))
        .filter(|class| matches!(class, Class::Snapshot | Class::Mount))
        .ok_or("the class is snapshot or mount")?;
    let mut options = Options {
        class,
        bin_dir: PathBuf::from("/run/current-system/sw/bin"),
        mount_root: PathBuf::from("/run/sysdeck-backup-mnt"),
        volumes: None,
    };
    while let Some(arg) = args.next() {
        let value = args.next().ok_or("an option needs a value")?;
        match arg.as_str() {
            "--bin-dir" => options.bin_dir = value.into(),
            "--mount-root" => options.mount_root = value.into(),
            "--volumes" => options.volumes = Some(value.into()),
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

/// The class, with the list of volumes held to if it makes snapshots. A class that cannot have
/// what it needs serves nothing: the client sees the connection close.
fn class_serving(options: &Options, stream: &UnixStream) -> Result<Served, &'static str> {
    let runner = LvmRunner::new(
        Exec::new(&options.bin_dir, COMMAND_WAIT),
        &options.mount_root,
    );
    let served = match options.class {
        Class::Mount => serve(Class::Mount, stream, stream, &mut { runner }),
        Class::ZfsSnapshot | Class::ZfsMount | Class::BtrfsSnapshot | Class::BtrfsMount => {
            return Err("the classes of ZFS and of Btrfs are served by other programs");
        }
        Class::Snapshot => {
            let path = options
                .volumes
                .as_ref()
                .ok_or("the snapshot class needs --volumes")?;
            let list = load_volumes(path).map_err(|_| "the list of volumes cannot be read")?;
            serve(
                Class::Snapshot,
                stream,
                stream,
                &mut Allowed::new(runner, list),
            )
        }
    };
    served.map_err(|_| "the connection failed")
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
    // What is said to the journal is the verb and the reason, never a value from the request.
    match class_serving(&options, &stream) {
        Ok(Served::Done(verb)) => {
            eprintln!("served {verb}");
            ExitCode::SUCCESS
        }
        Ok(Served::Refused(why)) => {
            eprintln!("refused: {why}");
            ExitCode::from(1)
        }
        Err(why) => {
            eprintln!("sysdeck-backup-run: {why}");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|a| (*a).to_owned()).collect()
    }

    #[test]
    fn this_program_serves_the_two_classes_of_lvm_and_not_the_ones_of_zfs_or_btrfs() {
        assert!(options(args(&["snapshot"])).is_ok());
        assert!(options(args(&["mount"])).is_ok());
        for other in [
            "zfs-snapshot",
            "zfs-mount",
            "btrfs-snapshot",
            "btrfs-mount",
            "",
            "zfs",
            "btrfs",
        ] {
            assert!(options(args(&[other])).is_err(), "{other:?}");
        }
        assert!(options(Vec::new()).is_err());
    }
}
