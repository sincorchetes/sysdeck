//! The ZFS of the machine: where `zpool` and `zfs` are, and the files that say a disk is free.

use std::{fs, path::Path, process::Command as Process, time::Duration};

use sysdeck_backup_proc::{Error as Stopped, run_said};
use sysdeck_core::zfs::{Command, Program};
use zeroize::Zeroizing;

use super::{Zfs, disks};

/// Debian and Arch put them in `sbin` or `bin`; NixOS has them in the system profile.
const PLACES: [&str; 3] = ["/usr/sbin", "/usr/bin", "/run/current-system/sw/bin"];

/// How long one command has: the unit that runs this gives the whole request five minutes.
const DEADLINE: Duration = Duration::from_secs(240);
/// The most that is read of each output of a command.
const MOST_OUTPUT: usize = 8_388_608;

pub struct SystemZfs;

fn find(program: Program) -> Option<String> {
    find_in(&PLACES, program)
}

/// The first of `places` that has the program as a file.
fn find_in(places: &[&str], program: Program) -> Option<String> {
    let name = match program {
        Program::Zpool => "zpool",
        Program::Zfs => "zfs",
    };
    places
        .iter()
        .map(|dir| format!("{dir}/{name}"))
        .find(|path| Path::new(path).is_file())
}

/// Runs `program` for `command`, bounded in time and in what it may print
/// (`sysdeck_backup_proc`): this process is root, and what `zfs` lists is as long as the names
/// that whoever may make datasets chose.
pub(super) fn run_tool(
    program: &str,
    command: &Command,
    deadline: Duration,
) -> Result<String, String> {
    let mut process = Process::new(program);
    process
        .args(&command.args)
        .env_clear()
        .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
        .env("LC_ALL", "C.UTF-8");
    // The passphrase goes in one line and the pipe is closed: it is in no argument and in no
    // file, and the copy made for the line is wiped.
    let line = command.stdin.as_ref().map(|secret| {
        let mut line = Zeroizing::new(Vec::with_capacity(secret.expose().len().saturating_add(1)));
        line.extend_from_slice(secret.expose().as_bytes());
        line.push(b'\n');
        line
    });
    let said = run_said(
        &mut process,
        line.as_ref().map(|line| line.as_slice()),
        deadline,
        MOST_OUTPUT,
    )
    .map_err(|stopped| why(stopped).to_owned())?;
    if said.success {
        return Ok(String::from_utf8_lossy(&said.stdout).into_owned());
    }
    let both = [said.stderr, said.stdout].concat();
    Err(String::from_utf8_lossy(&both).trim().to_owned())
}

/// Why a command was not run to its end, for whoever asked.
fn why(stopped: Stopped) -> &'static str {
    match stopped {
        Stopped::Spawn => "the command of ZFS could not be run",
        Stopped::TimedOut => "the command of ZFS took too long and was given up on",
        Stopped::TooMuch => "the command of ZFS printed more than is read",
    }
}

impl Zfs for SystemZfs {
    fn run(&self, command: &Command) -> Result<String, String> {
        let program = find(command.program).ok_or("ZFS is not installed")?;
        run_tool(&program, command, DEADLINE)
    }

    fn device_free(&self, device: &str) -> Result<(), String> {
        let in_use = ["/proc/self/mounts", "/proc/swaps"]
            .iter()
            .filter_map(|file| fs::read_to_string(file).ok())
            .collect::<Vec<_>>()
            .join("\n");
        disks::free(Path::new("/sys/class/block"), &in_use, device)
    }
}

#[cfg(test)]
#[path = "system_tests.rs"]
mod tests;
