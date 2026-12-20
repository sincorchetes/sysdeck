//! `sysdeck-backup-run-btrfs <class> [--bin-dir D] [--mount-root D] [--volumes F]`: one class of the Btrfs
//! backups, serving the one connection that systemd gives it as its standard input and output
//! (`Accept=yes`), and then ending. `class` is `btrfs-snapshot` or `btrfs-mount`; each serves only the
//! verbs of its job, so the unit of one cannot be made to do the other's work. It holds no capability of
//! its own: the unit gives `CAP_SYS_ADMIN`.

use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use sysdeck_backup_btrfs::CommandRunner;
use sysdeck_backup_btrfs_run::{Allowed, Deadlines, RealExec, RealHost, Rooted, load_subvolumes};
use sysdeck_backup_wire::{Class, Served, serve_btrfs};

/// A client that does not finish its request in this time is let go.
const REQUEST_WAIT: Duration = Duration::from_secs(30);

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
        .filter(|class| matches!(class, Class::BtrfsSnapshot | Class::BtrfsMount))
        .ok_or("the class is btrfs-snapshot or btrfs-mount")?;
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

/// The class, with the list of subvolumes held to if it makes snapshots, and always with the folder of
/// the mounts. A class that cannot have what it needs serves nothing: the client sees the connection
/// close.
fn class_serving(options: &Options, stream: &UnixStream) -> Result<Served, &'static str> {
    let runner = CommandRunner::new(
        RealExec::new(&options.bin_dir, Deadlines::STANDARD),
        RealHost::new(),
    );
    let served = match options.class {
        Class::BtrfsMount => serve_btrfs(
            Class::BtrfsMount,
            stream,
            stream,
            &mut Rooted::new(runner, &options.mount_root),
        ),
        Class::BtrfsSnapshot => {
            let path = options
                .volumes
                .as_ref()
                .ok_or("the snapshot class needs --volumes")?;
            let subvolumes = load_subvolumes(path).map_err(|_| "the list cannot be read")?;
            serve_btrfs(
                Class::BtrfsSnapshot,
                stream,
                stream,
                &mut Rooted::new(Allowed::new(runner, subvolumes), &options.mount_root),
            )
        }
        _ => return Err("the classes of LVM and of ZFS are served by other programs"),
    };
    served.map_err(|_| "the connection failed")
}

fn main() -> ExitCode {
    let options = match options(std::env::args().skip(1).collect()) {
        Ok(options) => options,
        Err(why) => {
            eprintln!("sysdeck-backup-run-btrfs: {why}");
            return ExitCode::from(2);
        }
    };
    let stream = match connection() {
        Ok(stream) => stream,
        Err(error) => {
            eprintln!(
                "sysdeck-backup-run-btrfs: no connection on standard input ({})",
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
            eprintln!("sysdeck-backup-run-btrfs: {why}");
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
    fn this_program_serves_the_two_classes_of_btrfs_and_not_the_others() {
        assert!(options(args(&["btrfs-snapshot"])).is_ok());
        assert!(options(args(&["btrfs-mount"])).is_ok());
        for other in [
            "snapshot",
            "mount",
            "zfs-snapshot",
            "zfs-mount",
            "capture",
            "",
            "btrfs",
        ] {
            assert!(options(args(&[other])).is_err(), "{other:?}");
        }
        assert!(options(Vec::new()).is_err());
    }

    #[test]
    fn an_option_needs_a_value_and_must_be_one_of_ours() {
        assert!(options(args(&["btrfs-mount", "--bin-dir"])).is_err());
        assert!(options(args(&["btrfs-mount", "--nope", "/x"])).is_err());
        let ok = options(args(&[
            "btrfs-snapshot",
            "--bin-dir",
            "/b",
            "--volumes",
            "/v",
        ]))
        .unwrap();
        assert_eq!(ok.bin_dir, PathBuf::from("/b"));
        assert_eq!(ok.volumes, Some(PathBuf::from("/v")));
        let root = options(args(&["btrfs-mount", "--mount-root", "/m"])).unwrap();
        assert_eq!(root.mount_root, PathBuf::from("/m"));
        let default = options(args(&["btrfs-mount"])).unwrap();
        assert_eq!(default.mount_root, PathBuf::from("/run/sysdeck-backup-mnt"));
    }
}
