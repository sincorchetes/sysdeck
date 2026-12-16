//! The ZFS of the machine: where `zpool` and `zfs` are, and the files that say a disk is free.

use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command as Process, Stdio},
};

use sysdeck_core::zfs::{Command, Program};

use super::{Zfs, disks};

/// Debian and Arch put them in `sbin` or `bin`; NixOS has them in the system profile.
const PLACES: [&str; 3] = ["/usr/sbin", "/usr/bin", "/run/current-system/sw/bin"];

pub struct SystemZfs;

fn find(program: Program) -> Option<String> {
    let name = match program {
        Program::Zpool => "zpool",
        Program::Zfs => "zfs",
    };
    PLACES
        .iter()
        .map(|dir| format!("{dir}/{name}"))
        .find(|path| Path::new(path).is_file())
}

impl Zfs for SystemZfs {
    fn run(&self, command: &Command) -> Result<String, String> {
        let program = find(command.program).ok_or("ZFS is not installed")?;
        let mut child = Process::new(program)
            .args(&command.args)
            .env_clear()
            .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
            .env("LC_ALL", "C.UTF-8")
            .stdin(if command.stdin.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| e.to_string())?;
        if let (Some(secret), Some(mut stdin)) = (&command.stdin, child.stdin.take()) {
            // The passphrase goes in one line and the pipe is closed: it is in no argument and
            // in no file.
            writeln!(stdin, "{}", secret.expose()).map_err(|e| e.to_string())?;
        }
        let output = child.wait_with_output().map_err(|e| e.to_string())?;
        if output.status.success() {
            return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
        }
        let said = [output.stderr, output.stdout].concat();
        Err(String::from_utf8_lossy(&said).trim().to_owned())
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
