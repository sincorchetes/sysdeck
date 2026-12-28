//! One command at a time: absolute path, arguments one by one, no shell, a clean environment, a
//! deadline and a cap on what it may print.

use std::io::Read;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use sysdeck_backup_proc::ToolDirs;
use sysdeck_backup_snap::RunnerError;

/// More than this on the standard output is not a listing of ours.
pub const MAX_OUTPUT: u64 = 1 << 20;
const POLL: Duration = Duration::from_millis(10);
/// What has `mount` of util-linux ask with mount(2) and not with the newer calls.
const MOUNT_CALL: (&str, &str) = ("LIBMOUNT_FORCE_MOUNT2", "always");
const BUSY_TRIES: u32 = 20;
const BUSY_WAIT: Duration = Duration::from_millis(25);

pub struct Exec {
    bin_dirs: ToolDirs,
    deadline: Duration,
    show_errors: bool,
}

pub struct Output {
    pub ok: bool,
    pub stdout: String,
}

impl Exec {
    /// Each program is the one of the first folder of `bin_dirs` that has it, never one found by `PATH`.
    pub fn new(bin_dirs: &ToolDirs, deadline: Duration) -> Self {
        Self {
            bin_dirs: bin_dirs.clone(),
            deadline,
            show_errors: false,
        }
    }

    /// For a person running the probe: what a command says on its error output is passed on.
    pub fn showing_errors(mut self) -> Self {
        self.show_errors = true;
        self
    }

    /// `Failed` if the program cannot start or prints too much, `TimedOut` past the deadline
    /// (the process is killed and not waited for: a process in the uninterruptible state of a
    /// frozen file system does not die, and the caller must not hang with it).
    pub fn run(&self, program: &str, args: &[&str]) -> Result<Output, RunnerError> {
        let stderr = if self.show_errors {
            Stdio::inherit()
        } else {
            Stdio::null()
        };
        let mut command = Command::new(self.bin_dirs.find(program));
        command
            .args(args)
            .env_clear()
            .env("LC_ALL", "C")
            .env("PATH", self.bin_dirs.path_env())
            // `mount` then asks with mount(2), whose options a profile of AppArmor sees; with the
            // calls it would use otherwise the profile sees a move and no option (L1 of
            // `docs/design/security-audit.md`).
            .env(MOUNT_CALL.0, MOUNT_CALL.1)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(stderr);
        let mut child = spawn(&mut command)?;
        let mut pipe = child.stdout.take().ok_or(RunnerError::Failed)?;
        let reader = thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = (&mut pipe).take(MAX_OUTPUT + 1).read_to_end(&mut bytes);
            bytes
        });
        let started = Instant::now();
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) if started.elapsed() < self.deadline => thread::sleep(POLL),
                Ok(None) => {
                    let _ = child.kill();
                    return Err(RunnerError::TimedOut);
                }
                Err(_) => return Err(RunnerError::Failed),
            }
        };
        let bytes = reader.join().map_err(|_| RunnerError::Failed)?;
        if bytes.len() as u64 > MAX_OUTPUT {
            return Err(RunnerError::Failed);
        }
        let stdout = String::from_utf8(bytes).map_err(|_| RunnerError::Failed)?;
        Ok(Output {
            ok: status.success(),
            stdout,
        })
    }
}

/// A program that is being replaced (a package update, or a file another thread has just written
/// and a `fork` still holds) is briefly busy to `exec`: that, and only that, is tried again a few
/// times.
fn spawn(command: &mut Command) -> Result<std::process::Child, RunnerError> {
    for _ in 0..BUSY_TRIES {
        match command.spawn() {
            Ok(child) => return Ok(child),
            Err(error) if error.kind() == std::io::ErrorKind::ExecutableFileBusy => {
                thread::sleep(BUSY_WAIT);
            }
            Err(_) => return Err(RunnerError::Failed),
        }
    }
    Err(RunnerError::Failed)
}
