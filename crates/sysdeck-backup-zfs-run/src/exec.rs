//! One command at a time: the path of the tool in a folder of ours, a deadline that depends on what is
//! asked, and what the layer of ZFS makes of what comes back. The process itself (no shell, a clean
//! environment, the deadline, the kill without waiting, the cap on the output) is
//! `sysdeck-backup-proc`.

use std::path::PathBuf;
use std::time::Duration;

use sysdeck_backup_proc::{self as proc, ToolDirs};
use sysdeck_backup_zfs::{Call, Exec, ExecError, MOST_OUTPUT, Output, Tool};

/// How long each kind of call has. Reading and marking are quick; taking a snapshot away, mounting
/// and unmounting may wait for the pool or for whoever has the files open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Deadlines {
    pub quick: Duration,
    pub slow: Duration,
}

impl Deadlines {
    /// 30 s to read, list, hold, release and snapshot; 120 s to destroy, mount and unmount. The
    /// unit lives longer than the slowest of them.
    pub const STANDARD: Self = Self {
        quick: Duration::from_secs(30),
        slow: Duration::from_secs(120),
    };

    pub fn of(&self, call: &Call) -> Duration {
        match (call.tool, call.args.first().map(String::as_str)) {
            (Tool::Mount | Tool::Umount, _) | (Tool::Zfs, Some("destroy")) => self.slow,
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
            Tool::Zfs => "zfs",
            Tool::Mount => "mount",
            Tool::Umount => "umount",
        })
    }
}

impl Exec for RealExec {
    /// `TimedOut` past the deadline: the process is killed and not waited for. What a command prints
    /// has to be text.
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
        let stdout = String::from_utf8(done.stdout).map_err(|_| ExecError::Spawn)?;
        Ok(Output {
            success: done.success,
            stdout,
        })
    }
}
