//! The command line of `sysdeck-backup-cycle` (`docs/design/cli.md`): nothing, which serves one run
//! on the connection that systemd gives it, or `sweep`, which sweeps and ends (what `ExecStopPost=`
//! of the unit does), and the options for a trial on a machine of its own. The unit gives `--capture
//! SOCKET` or nothing, and `sweep` after it stops.

use std::ffi::OsString;
use std::io::Write;
use std::path::PathBuf;

use sysdeck_cli::{Opt, Rest, Spec, USAGE, Version, Words, handle};

use crate::Paths;

const fn option(long: &'static str, value: &'static str, help: &'static str) -> Opt<'static> {
    Opt {
        long,
        short: None,
        value: Some(value),
        help,
    }
}

const OPTIONS: &[Opt<'static>] = &[
    option(
        "state-dir",
        "DIR",
        "The journals and the locks of the runs.",
    ),
    option("mount-root", "DIR", "Where the snapshots are mounted."),
    option(
        "snapshot-socket",
        "SOCKET",
        "The class of LVM that makes snapshots.",
    ),
    option(
        "mount-socket",
        "SOCKET",
        "The class of LVM that mounts them.",
    ),
    option(
        "zfs-snapshot-socket",
        "SOCKET",
        "The class of ZFS that makes snapshots.",
    ),
    option(
        "zfs-mount-socket",
        "SOCKET",
        "The class of ZFS that mounts them.",
    ),
    option(
        "btrfs-snapshot-socket",
        "SOCKET",
        "The class of Btrfs that makes snapshots.",
    ),
    option(
        "btrfs-mount-socket",
        "SOCKET",
        "The class of Btrfs that mounts them.",
    ),
    option("history", "FILE", "What each run leaves for the schedule."),
    option("volumes", "FILE", "The volumes that may be backed up."),
    option(
        "guests",
        "FILE",
        "The profile of the machines that are frozen around a snapshot.",
    ),
    option("guest-socket", "SOCKET", "The unit that freezes them."),
    option(
        "capture",
        "SOCKET",
        "The class that copies: without it a run is a trial.",
    ),
];

const SPEC: Spec<'static> = Spec {
    name: "sysdeck-backup-cycle",
    about: "Serves one run on the connection that systemd gives it as its input and output (Accept=yes), or with the word sweep sweeps what a run left and ends. The options are for a trial on a machine of its own.",
    usage: "[sweep] [OPTIONS]",
    options: OPTIONS,
    rest: Rest::Collect,
    words: Words::EN,
    version: Version::HERE,
};

/// What was asked.
#[derive(Debug)]
pub struct Line {
    /// `sweep` was said: sweep and end, instead of serving a run.
    pub sweeping: bool,
    pub paths: Paths,
    /// The socket of the class that copies; none is a trial.
    pub capture: Option<PathBuf>,
}

/// The path that an option of the table changes. Every option but `capture` has one.
fn slot<'a>(paths: &'a mut Paths, long: &str) -> Option<&'a mut PathBuf> {
    Some(match long {
        "state-dir" => &mut paths.state_dir,
        "mount-root" => &mut paths.mount_root,
        "snapshot-socket" => &mut paths.snapshot_socket,
        "mount-socket" => &mut paths.mount_socket,
        "zfs-snapshot-socket" => &mut paths.zfs_snapshot_socket,
        "zfs-mount-socket" => &mut paths.zfs_mount_socket,
        "btrfs-snapshot-socket" => &mut paths.btrfs_snapshot_socket,
        "btrfs-mount-socket" => &mut paths.btrfs_mount_socket,
        "history" => &mut paths.history,
        "volumes" => &mut paths.volumes,
        "guests" => &mut paths.guests,
        "guest-socket" => &mut paths.guest_socket,
        _ => return None,
    })
}

/// What the command line asks, starting from `paths`, or the code to end with after the help, the
/// version or the reason has been written.
pub fn read(
    args: &[OsString],
    out: &mut dyn Write,
    err: &mut dyn Write,
    mut paths: Paths,
) -> Result<Line, u8> {
    let parsed = handle(&SPEC, args, out, err)?;
    let sweeping = match parsed.rest.as_slice() {
        [] => false,
        [word] if word == "sweep" => true,
        _ => {
            let _ = write!(
                err,
                "{name}: give nothing, or the word sweep\n{try_help} '{name} --help'.\n",
                name = SPEC.name,
                try_help = SPEC.words.try_help
            );
            return Err(USAGE);
        }
    };
    for opt in OPTIONS {
        if let (Some(value), Some(to)) = (parsed.value(opt.long), slot(&mut paths, opt.long)) {
            *to = PathBuf::from(value);
        }
    }
    let capture = parsed.value("capture").map(PathBuf::from);
    Ok(Line {
        sweeping,
        paths,
        capture,
    })
}

#[cfg(test)]
mod tests;
