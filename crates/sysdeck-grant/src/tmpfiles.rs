//! `systemd-tmpfiles`, which is the one that applies a grant: here it is only told which file. One
//! command, by its full path, with a clean environment, a deadline and a cap on what it says.

use std::{
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

use sysdeck_backup_proc::{Error as RunError, run_said};

const DEADLINE: Duration = Duration::from_secs(60);
const MOST_OUTPUT: usize = 64 * 1024;
/// What is repeated of what it said.
const MOST_SAID: usize = 300;
const PROGRAMS: [&str; 3] = [
    "/usr/bin/systemd-tmpfiles",
    "/bin/systemd-tmpfiles",
    "/run/current-system/sw/bin/systemd-tmpfiles",
];

/// What applies a file of rules.
pub trait Tmpfiles {
    /// Applies the rules of `file`, which is given by its full path, or says why not.
    fn create(&mut self, file: &Path) -> Result<(), String>;
}

/// The program of systemd.
pub struct SystemdTmpfiles {
    program: PathBuf,
}

impl SystemdTmpfiles {
    /// The program that was `given`, or the first of the usual places that has it. It is never
    /// looked for in `PATH`.
    pub fn find(given: Option<PathBuf>) -> Option<Self> {
        let usual = || PROGRAMS.iter().map(PathBuf::from).find(|p| p.is_file());
        let program = given.or_else(usual)?;
        (program.is_absolute() && program.is_file()).then_some(Self { program })
    }
}

impl Tmpfiles for SystemdTmpfiles {
    fn create(&mut self, file: &Path) -> Result<(), String> {
        let mut command = Command::new(&self.program);
        command.arg("--create").arg(file).env_clear();
        command.env("LC_ALL", "C");
        if let Some(folder) = self.program.parent() {
            command.env("PATH", folder);
        }
        match run_said(&mut command, None, DEADLINE, MOST_OUTPUT) {
            Ok(said) if said.success => Ok(()),
            Ok(said) => Err(format!("it said: {}", clean(&said.stderr))),
            Err(RunError::Spawn) => Err("it could not be started".into()),
            Err(RunError::TimedOut) => Err("it did not end in time".into()),
            Err(RunError::TooMuch) => Err("it said more than is read".into()),
        }
    }
}

/// The start of what a program said, on one line and with nothing a terminal would obey.
pub(crate) fn clean(said: &[u8]) -> String {
    let text = String::from_utf8_lossy(said);
    let line: String = text
        .trim()
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(MOST_SAID)
        .collect();
    if line.is_empty() {
        "nothing".into()
    } else {
        line
    }
}

#[cfg(test)]
mod tests;
