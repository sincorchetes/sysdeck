//! `udevadm`, which has the rules of udev run again for the devices of a grant once it is given
//! or taken away: the scripts they run give the files of `/sys` only while the grant is on, and
//! take them back otherwise. One command, by its full path, with a clean environment, a deadline
//! and a cap on what it says, as `systemd-tmpfiles`.

use std::{path::PathBuf, process::Command, time::Duration};

use sysdeck_backup_proc::{Error as RunError, run_said};

use crate::tmpfiles::clean;

const DEADLINE: Duration = Duration::from_secs(60);
const MOST_OUTPUT: usize = 64 * 1024;
const PROGRAMS: [&str; 3] = [
    "/usr/bin/udevadm",
    "/bin/udevadm",
    "/run/current-system/sw/bin/udevadm",
];

/// What has the rules of udev run again.
pub trait Udev {
    /// Runs them for every device of these kinds, and waits until they ran, or says why not.
    fn trigger(&mut self, subsystems: &[&str]) -> Result<(), String>;
}

/// The program of systemd.
pub struct Udevadm {
    program: PathBuf,
}

impl Udevadm {
    /// The program that was `given`, or the first of the usual places that has it. It is never
    /// looked for in `PATH`.
    pub fn find(given: Option<PathBuf>) -> Option<Self> {
        let usual = || PROGRAMS.iter().map(PathBuf::from).find(|p| p.is_file());
        let program = given.or_else(usual)?;
        (program.is_absolute() && program.is_file()).then_some(Self { program })
    }
}

/// The words of the command, after the program.
pub fn arguments(subsystems: &[&str]) -> Vec<String> {
    let mut words = vec![
        "trigger".to_owned(),
        "--action=change".to_owned(),
        "--settle".to_owned(),
    ];
    words.extend(subsystems.iter().map(|s| format!("--subsystem-match={s}")));
    words
}

impl Udev for Udevadm {
    fn trigger(&mut self, subsystems: &[&str]) -> Result<(), String> {
        let mut command = Command::new(&self.program);
        command.args(arguments(subsystems)).env_clear();
        command.env("LC_ALL", "C");
        match run_said(&mut command, None, DEADLINE, MOST_OUTPUT) {
            Ok(said) if said.success => Ok(()),
            Ok(said) => Err(format!("it said: {}", clean(&said.stderr))),
            Err(RunError::Spawn) => Err("it could not be started".into()),
            Err(RunError::TimedOut) => Err("it did not end in time".into()),
            Err(RunError::TooMuch) => Err("it said more than is read".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rules_are_run_again_for_the_kinds_named_and_waited_for() {
        assert_eq!(
            arguments(&["cpu", "hwmon"]),
            [
                "trigger",
                "--action=change",
                "--settle",
                "--subsystem-match=cpu",
                "--subsystem-match=hwmon"
            ]
        );
    }

    #[test]
    fn a_program_is_taken_only_by_its_full_path_and_if_it_is_a_file() {
        assert!(Udevadm::find(Some("udevadm".into())).is_none());
        assert!(Udevadm::find(Some("/nonexistent/udevadm".into())).is_none());
        assert!(Udevadm::find(Some("/".into())).is_none());
    }
}
