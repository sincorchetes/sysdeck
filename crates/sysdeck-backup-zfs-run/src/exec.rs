//! One command at a time: the path of the tool in a folder of ours, arguments one by one, no shell,
//! a clean environment, a deadline that depends on what is asked, and a cap on what it may print.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use sysdeck_backup_zfs::{Call, Exec, ExecError, MOST_OUTPUT, Output, Tool};

const POLL: Duration = Duration::from_millis(10);
const BUSY_TRIES: u32 = 20;
const BUSY_WAIT: Duration = Duration::from_millis(25);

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
    bin_dir: PathBuf,
    deadlines: Deadlines,
}

impl RealExec {
    /// The tools are looked up in `bin_dir` only, never by `PATH`.
    pub fn new(bin_dir: &Path, deadlines: Deadlines) -> Self {
        Self {
            bin_dir: bin_dir.to_path_buf(),
            deadlines,
        }
    }

    fn program(&self, tool: Tool) -> PathBuf {
        self.bin_dir.join(match tool {
            Tool::Zfs => "zfs",
            Tool::Mount => "mount",
            Tool::Umount => "umount",
        })
    }
}

impl Exec for RealExec {
    /// `TimedOut` past the deadline: the process is killed and not waited for, because one in the
    /// uninterruptible state of a stuck pool does not die and the class must not hang with it.
    fn run(&mut self, call: &Call) -> Result<Output, ExecError> {
        let mut command = Command::new(self.program(call.tool));
        command
            .args(&call.args)
            .env_clear()
            .env("LC_ALL", "C")
            .env("PATH", &self.bin_dir)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut child = spawn(&mut command)?;
        let mut pipe = child.stdout.take().ok_or(ExecError::Spawn)?;
        let reader = thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = (&mut pipe)
                .take(MOST_OUTPUT as u64 + 1)
                .read_to_end(&mut bytes);
            bytes
        });
        let deadline = self.deadlines.of(call);
        let started = Instant::now();
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) if started.elapsed() < deadline => thread::sleep(POLL),
                Ok(None) => {
                    let _ = child.kill();
                    return Err(ExecError::TimedOut);
                }
                Err(_) => return Err(ExecError::Spawn),
            }
        };
        let bytes = reader.join().map_err(|_| ExecError::Spawn)?;
        if bytes.len() > MOST_OUTPUT {
            return Err(ExecError::TooMuch);
        }
        let stdout = String::from_utf8(bytes).map_err(|_| ExecError::Spawn)?;
        Ok(Output {
            success: status.success(),
            stdout,
        })
    }
}

/// A program that is being replaced is briefly busy to `exec`: that, and only that, is tried again.
fn spawn(command: &mut Command) -> Result<Child, ExecError> {
    for _ in 0..BUSY_TRIES {
        match command.spawn() {
            Ok(child) => return Ok(child),
            Err(error) if error.kind() == std::io::ErrorKind::ExecutableFileBusy => {
                thread::sleep(BUSY_WAIT);
            }
            Err(_) => return Err(ExecError::Spawn),
        }
    }
    Err(ExecError::Spawn)
}
