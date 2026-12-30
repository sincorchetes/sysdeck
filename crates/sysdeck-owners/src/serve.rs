//! The probe's side of the channel: answer "is this process one of ours" and nothing else, until
//! the other end is closed. The probe lives outside the Landlock domain of its service, which is
//! the whole point of it: Landlock keeps a confined process from reading `/proc/<pid>/exe` of any
//! process that is not confined with it.

use std::{
    fs::File,
    io::Read,
    os::fd::{AsFd, AsRawFd, OwnedFd},
    path::Path,
};

use rustix::event::{PollFd, PollFlags, poll};

use crate::{
    Denied, channel,
    channel::Received,
    door_wire,
    looks::{Look, at_the_door},
    of_process, program_wire,
    programs::{self, Program, Unidentified, identify},
    wire::{self, Kind},
};

/// How a conversation ended. Every end but `Closed` is the other side breaking the protocol.
#[derive(Debug, PartialEq, Eq)]
pub enum Ended {
    Closed,
    Refused,
    Failed,
}

/// Answers on `socket` until it is closed or something that is not a request arrives: that ends
/// the conversation and no more is read.
pub fn serve(socket: &OwnedFd, proc: &Path, trusted: u32, names: &[&str]) -> Ended {
    // One byte more than a request, so that a longer message is seen as one.
    let mut buffer = [0u8; wire::REQUEST_LEN + 1];
    loop {
        let (len, fd) = match channel::receive(socket, &mut buffer) {
            Ok(Received::Message { len, fd }) => (len, fd),
            Ok(Received::Closed) => return Ended::Closed,
            Ok(Received::Refused) => return Ended::Refused,
            Err(_) => return Ended::Failed,
        };
        let (Some((kind, pid)), Some(fd)) = (wire::kind_of(&buffer[..len]), fd) else {
            return Ended::Refused;
        };
        let reply = match kind {
            Kind::Owner => wire::reply(&answer(&fd, pid, proc, trusted, names)),
            Kind::Program => program_wire::reply(&answer_program(&fd, pid, proc)),
            Kind::Door => door_wire::reply(&answer_door(&fd, pid, proc, trusted, names)).to_vec(),
        };
        if channel::send(socket, &reply, None).is_err() {
            return Ended::Failed;
        }
    }
}

/// The program of the process that `pidfd` holds, with the same care as [`answer`]: it is `pid`,
/// and it is there still when its file has been read and hashed.
fn answer_program(pidfd: &OwnedFd, pid: u32, proc: &Path) -> Result<Program, Unidentified> {
    if pid_of_descriptor(pidfd) != Some(pid) || has_exited(pidfd) {
        return Err(Unidentified::Gone);
    }
    let program = identify(proc, pid, programs::BUDGET);
    if has_exited(pidfd) {
        return Err(Unidentified::Gone);
    }
    program
}

/// The verdict on the process that `pidfd` holds, which has to be `pid`, and which has to be
/// there still when the file was read: a pid that was reused meanwhile is not the process that
/// was asked about.
fn answer(
    pidfd: &OwnedFd,
    pid: u32,
    proc: &Path,
    trusted: u32,
    names: &[&str],
) -> Result<(), Denied> {
    if pid_of_descriptor(pidfd) != Some(pid) || has_exited(pidfd) {
        return Err(gone(
            pid,
            "it is not the process that was asked about, or it exited before its file was read",
        ));
    }
    let verdict = of_process(proc, pid, trusted, names);
    if has_exited(pidfd) {
        return Err(gone(pid, "it exited while its file was read"));
    }
    verdict
}

/// The look of the door at the process that `pidfd` holds, with the same care as [`answer`].
fn answer_door(
    pidfd: &OwnedFd,
    pid: u32,
    proc: &Path,
    trusted: u32,
    names: &[&str],
) -> Result<Look, Denied> {
    if pid_of_descriptor(pidfd) != Some(pid) || has_exited(pidfd) {
        return Err(gone(
            pid,
            "it is not the process that came to the door, or it exited",
        ));
    }
    let look = at_the_door(proc, pid, trusted, names);
    if has_exited(pidfd) {
        return Err(gone(pid, "it exited while it was looked at"));
    }
    look
}

/// A process that is not the one asked about or is gone, with why said on stderr.
fn gone(pid: u32, why: &str) -> Denied {
    eprintln!("sysdeck-owners: pid {pid} could not be told: {why}");
    Denied::Unknown
}

/// The pid that the kernel says a process descriptor is of.
fn pid_of_descriptor(pidfd: &OwnedFd) -> Option<u32> {
    let info = File::open(format!("/proc/self/fdinfo/{}", pidfd.as_raw_fd())).ok()?;
    let mut text = String::new();
    info.take(4096).read_to_string(&mut text).ok()?;
    let line = text.lines().find_map(|line| line.strip_prefix("Pid:"))?;
    line.trim().parse().ok()
}

/// A process descriptor can be read once its process has exited.
pub(crate) fn has_exited(pidfd: &OwnedFd) -> bool {
    let held = pidfd.as_fd();
    let mut fds = [PollFd::new(&held, PollFlags::IN)];
    match poll(
        &mut fds,
        Some(&rustix::time::Timespec {
            tv_sec: 0,
            tv_nsec: 0,
        }),
    ) {
        Ok(ready) => ready > 0,
        Err(_) => true,
    }
}

#[cfg(test)]
mod tests;
