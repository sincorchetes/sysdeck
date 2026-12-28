//! `sysdeck-backup-run-zfs CLASS [--bin-dir DIRS] [--mount-root DIR] [--volumes FILE]`: one class of the
//! ZFS backups, serving the one connection that systemd gives it as its standard input and output
//! (`Accept=yes`), and then ending. `CLASS` is `zfs-snapshot` or `zfs-mount`; each serves only the
//! verbs of its job, so the unit of one cannot be made to do the other's work. It holds no
//! capability of its own: the unit gives `CAP_SYS_ADMIN` and the device `/dev/zfs`. The line is read
//! with `sysdeck-cli` (`run_line` of `sysdeck-backup-wire`).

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
use std::io::{stderr, stdout};
use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;
use std::process::ExitCode;
use std::time::Duration;

use sysdeck_backup_wire::run_line::{self, RunLine};
use sysdeck_backup_wire::{Class, Served, serve_zfs};
use sysdeck_backup_zfs::CommandRunner;
use sysdeck_backup_zfs_run::{Allowed, Deadlines, RealExec, Rooted, load_datasets};
use sysdeck_cli::{Rest, Spec, Version, Words};

/// A client that does not finish its request in this time is let go.
const REQUEST_WAIT: Duration = Duration::from_secs(30);

const SPEC: Spec<'static> = Spec {
    name: "sysdeck-backup-run-zfs",
    about: "Serves one class of the ZFS backups on the connection that systemd gives it as its input and output (Accept=yes), and ends. CLASS is zfs-snapshot or zfs-mount; each serves only the verbs of its job. It holds no capability of its own: the unit gives CAP_SYS_ADMIN and the device /dev/zfs.",
    usage: run_line::SYNOPSIS,
    options: run_line::OPTIONS,
    rest: Rest::Collect,
    words: Words::EN,
    version: Version::HERE,
};

const CLASSES: &[Class] = &[Class::ZfsSnapshot, Class::ZfsMount];

/// The connection, from the descriptor that systemd gave as standard input.
fn connection() -> std::io::Result<UnixStream> {
    let stream = UnixStream::from(std::io::stdin().as_fd().try_clone_to_owned()?);
    stream.set_read_timeout(Some(REQUEST_WAIT))?;
    stream.set_write_timeout(Some(REQUEST_WAIT))?;
    Ok(stream)
}

/// The class, with the list of datasets held to if it makes snapshots. A class that cannot have
/// what it needs serves nothing: the client sees the connection close.
fn class_serving(options: &RunLine, stream: &UnixStream) -> Result<Served, &'static str> {
    let runner = CommandRunner::new(RealExec::new(&options.bin_dirs, Deadlines::STANDARD));
    let served = match options.class {
        Class::ZfsMount => serve_zfs(
            Class::ZfsMount,
            stream,
            stream,
            &mut Rooted::new(runner, &options.mount_root),
        ),
        Class::ZfsSnapshot => {
            let path = options
                .volumes
                .as_ref()
                .ok_or("the snapshot class needs --volumes")?;
            let datasets = load_datasets(path).map_err(|_| "the list cannot be read")?;
            serve_zfs(
                Class::ZfsSnapshot,
                stream,
                stream,
                &mut Allowed::new(runner, datasets),
            )
        }
        _ => return Err("the classes of LVM and of Btrfs are served by other programs"),
    };
    served.map_err(|_| "the connection failed")
}

fn main() -> ExitCode {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let options = match RunLine::read(
        &SPEC,
        CLASSES,
        &args,
        &mut stdout().lock(),
        &mut stderr().lock(),
    ) {
        Ok(options) => options,
        Err(code) => return ExitCode::from(code),
    };
    let stream = match connection() {
        Ok(stream) => stream,
        Err(error) => {
            eprintln!(
                "sysdeck-backup-run-zfs: no connection on standard input ({})",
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
            eprintln!("sysdeck-backup-run-zfs: {why}");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn read(list: &[&str]) -> Result<RunLine, u8> {
        let args: Vec<OsString> = list.iter().map(OsString::from).collect();
        RunLine::read(&SPEC, CLASSES, &args, &mut Vec::new(), &mut Vec::new())
    }

    #[test]
    fn this_program_serves_the_two_classes_of_zfs_and_not_the_ones_of_lvm() {
        assert!(read(&["zfs-snapshot"]).is_ok());
        assert!(read(&["zfs-mount"]).is_ok());
        for other in [
            "snapshot",
            "mount",
            "capture",
            "btrfs-snapshot",
            "btrfs-mount",
            "",
            "zfs",
        ] {
            assert_eq!(read(&[other]), Err(2), "{other:?}");
        }
        assert_eq!(read(&[]), Err(2));
    }

    #[test]
    fn the_lines_of_the_units_are_read() {
        let snapshot = read(&["zfs-snapshot", "--bin-dir", "/b", "--volumes", "/v"]).unwrap();
        assert_eq!(
            snapshot.bin_dirs,
            sysdeck_backup_proc::ToolDirs::one(std::path::Path::new("/b"))
        );
        assert_eq!(snapshot.volumes, Some(PathBuf::from("/v")));
        let mount = read(&["zfs-mount", "--bin-dir", "/b", "--mount-root", "/m"]).unwrap();
        assert_eq!(mount.mount_root, PathBuf::from("/m"));
    }

    #[test]
    fn an_option_needs_a_value_and_must_be_one_of_ours() {
        assert_eq!(read(&["zfs-mount", "--bin-dir"]), Err(2));
        assert_eq!(read(&["zfs-mount", "--nope", "/x"]), Err(2));
    }
}
