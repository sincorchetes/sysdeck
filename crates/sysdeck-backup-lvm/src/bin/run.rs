//! `sysdeck-backup-run CLASS [--bin-dir DIRS] [--mount-root DIR] [--volumes FILE]`: one class of the
//! backups, serving the one connection that systemd gives it as its standard input and output
//! (`Accept=yes`), and then ending. `CLASS` is `snapshot` or `mount`; each serves only the verbs of
//! its job, whatever it is asked, so the unit of one cannot be made to do the other's work (see
//! `docs/design/backups.md`, "The wire of the classes"). It holds no capability of its own: the
//! unit gives `CAP_SYS_ADMIN`. The line is read with `sysdeck-cli` (`run_line` of
//! `sysdeck-backup-wire`).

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

use sysdeck_backup_lvm::{Allowed, Exec, LvmRunner, load_volumes};
use sysdeck_backup_wire::run_line::{self, RunLine};
use sysdeck_backup_wire::{Class, Served, serve};
use sysdeck_cli::{Rest, Spec, Version, Words};

/// A client that does not finish its request in this time is let go.
const REQUEST_WAIT: Duration = Duration::from_secs(30);
/// Each command of LVM or mount has this long.
const COMMAND_WAIT: Duration = Duration::from_secs(60);

const SPEC: Spec<'static> = Spec {
    name: "sysdeck-backup-run",
    about: "Serves one class of the LVM backups on the connection that systemd gives it as its input and output (Accept=yes), and ends. CLASS is snapshot or mount; each serves only the verbs of its job. It holds no capability of its own: the unit gives CAP_SYS_ADMIN.",
    usage: run_line::SYNOPSIS,
    options: run_line::OPTIONS,
    rest: Rest::Collect,
    words: Words::EN,
    version: Version::HERE,
};

const CLASSES: &[Class] = &[Class::Snapshot, Class::Mount];

/// The connection, from the descriptor that systemd gave as standard input.
fn connection() -> std::io::Result<UnixStream> {
    let stream = UnixStream::from(std::io::stdin().as_fd().try_clone_to_owned()?);
    stream.set_read_timeout(Some(REQUEST_WAIT))?;
    stream.set_write_timeout(Some(REQUEST_WAIT))?;
    Ok(stream)
}

/// The class, with the list of volumes held to if it makes snapshots. A class that cannot have
/// what it needs serves nothing: the client sees the connection close.
fn class_serving(options: &RunLine, stream: &UnixStream) -> Result<Served, &'static str> {
    let runner = LvmRunner::new(
        Exec::new(&options.bin_dirs, COMMAND_WAIT),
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

    fn read(list: &[&str]) -> Result<RunLine, u8> {
        let args: Vec<OsString> = list.iter().map(OsString::from).collect();
        RunLine::read(&SPEC, CLASSES, &args, &mut Vec::new(), &mut Vec::new())
    }

    #[test]
    fn this_program_serves_the_two_classes_of_lvm_and_not_the_ones_of_zfs_or_btrfs() {
        assert!(read(&["snapshot"]).is_ok());
        assert!(read(&["mount"]).is_ok());
        for other in [
            "zfs-snapshot",
            "zfs-mount",
            "btrfs-snapshot",
            "btrfs-mount",
            "",
            "zfs",
            "btrfs",
        ] {
            assert_eq!(read(&[other]), Err(2), "{other:?}");
        }
        assert_eq!(read(&[]), Err(2));
    }

    #[test]
    fn the_lines_of_the_units_are_read() {
        let line = read(&["snapshot", "--bin-dir", "/b", "--volumes", "/v"]).unwrap();
        assert_eq!(
            line.bin_dirs,
            sysdeck_backup_proc::ToolDirs::one(std::path::Path::new("/b"))
        );
        assert_eq!(line.volumes, Some(std::path::PathBuf::from("/v")));
    }
}
