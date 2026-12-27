//! One command at a time: the path of the tool in a folder of ours, a deadline that depends on what is
//! asked, and what the layer of Btrfs makes of what comes back. The process itself is
//! `sysdeck-backup-proc`.

use std::path::PathBuf;
use std::time::Duration;

use sysdeck_backup_btrfs::{Call, Exec, ExecError, MOST_OUTPUT, Output, Tool};
use sysdeck_backup_proc::{self as proc, ToolDirs};

/// How long each kind of call has. Reading and making a snapshot are quick; deleting one, mounting and
/// unmounting may wait for the file system or for whoever has the files open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Deadlines {
    pub quick: Duration,
    pub slow: Duration,
}

impl Deadlines {
    /// 30 s to list, show, count and snapshot; 120 s to delete, mount and unmount. The unit lives
    /// longer than the slowest of them.
    pub const STANDARD: Self = Self {
        quick: Duration::from_secs(30),
        slow: Duration::from_secs(120),
    };

    pub fn of(&self, call: &Call) -> Duration {
        let words: Vec<&str> = call.args.iter().take(2).map(String::as_str).collect();
        match (call.tool, words.as_slice()) {
            (Tool::Mount | Tool::Umount, _) | (Tool::Btrfs, ["subvolume", "delete"]) => self.slow,
            _ => self.quick,
        }
    }
}

pub struct RealExec {
    bin_dirs: ToolDirs,
    deadlines: Deadlines,
}

impl RealExec {
    /// Each tool is the one of the first folder of `bin_dirs` that has it, never one found by `PATH`.
    pub fn new(bin_dirs: &ToolDirs, deadlines: Deadlines) -> Self {
        Self {
            bin_dirs: bin_dirs.clone(),
            deadlines,
        }
    }

    fn program(&self, tool: Tool) -> PathBuf {
        self.bin_dirs.find(match tool {
            Tool::Btrfs => "btrfs",
            Tool::Mount => "mount",
            Tool::Umount => "umount",
        })
    }
}

impl Exec for RealExec {
    /// `TimedOut` past the deadline: the process is killed and not waited for. What `btrfs` prints
    /// is read **lossily**: the name of a subvolume of somebody else may be any bytes, and one that is
    /// not text must not stop the backups of the others. A character that is not text cannot make a
    /// path that we look for (ours are plain), so nothing is taken for ours by it.
    fn run(&mut self, call: &Call) -> Result<Output, ExecError> {
        let done = proc::run(
            &self.program(call.tool),
            &call.args,
            &self.bin_dirs.path_env(),
            self.deadlines.of(call),
            MOST_OUTPUT,
        )
        .map_err(|error| match error {
            proc::Error::Spawn => ExecError::Spawn,
            proc::Error::TimedOut => ExecError::TimedOut,
            proc::Error::TooMuch => ExecError::TooMuch,
        })?;
        Ok(Output {
            success: done.success,
            stdout: String::from_utf8_lossy(&done.stdout).into_owned(),
        })
    }
}
