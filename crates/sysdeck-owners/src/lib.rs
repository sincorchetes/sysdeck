//! Which programs of sysdeck may call a service of the session (the keyring, the clipboard): the
//! installed ones, found out by the daemon of the bus and by `/proc`, never by what a program
//! says of itself.
//!
//! An owner is a file named like one of the names the service lists that **belongs to root and
//! that nobody else can write**, in a folder that is the same, and that **is the file at its
//! path as whoever checks sees it**. A program of the user cannot make such a file, so it cannot
//! become an owner by copying itself or by being named `sysdeck`; and it cannot borrow the name
//! and the folder of an owner for another file of root's by mounting that file over the path in
//! a namespace of its own, since the path is looked at from outside that namespace.

#![forbid(unsafe_code)]

use std::{fs::File, os::unix::fs::MetadataExt, path::Path};

use futures_util::future::BoxFuture;

pub mod args;
mod bus;
pub mod channel;
pub mod door;
mod door_wire;
mod installed;
mod looks;
pub mod peer;
mod probe;
mod program_wire;
pub mod programs;
mod proven;
pub mod serve;
mod wire;

#[cfg(any(test, feature = "testing"))]
pub mod testing;

pub use bus::OnTheBus;
pub use bus::process_of;
pub use installed::{NotAtItsPath, runs_the_file_at_its_path};
pub use looks::Look;
pub use probe::{PROGRAM, Probe, socket_of};
pub use programs::{Program, Unidentified};

/// The user that must own an owner's file and its folder.
pub const ROOT: u32 = 0;
/// The bits of a mode that let the group or anyone else write.
const OTHERS_WRITE: u32 = 0o022;

/// Why a program is not an owner.
#[derive(Debug, PartialEq, Eq)]
pub enum Denied {
    /// It is a program that is not one of ours, or one that anybody could have written.
    NotOwner(String),
    /// The process is gone, or this sandbox cannot see it.
    Unknown,
    /// The call came by the bus, and the owners of this service come in at its door (`door`).
    AtTheDoor,
}

/// The owners of a connection that came in at the door: the handshake told who it is, and the
/// socket is that process's for the rest of its life, so every call on it is an owner's.
pub struct CameIn;

impl Owners for CameIn {
    fn check(&self, _sender: &str) -> BoxFuture<'_, Result<(), Denied>> {
        Box::pin(async { Ok(()) })
    }
}

/// The owners of a service on the bus, once they come in at its door: nobody on the bus is one,
/// whatever it runs (N-01: the bus names the process that opened a connection, not the one that
/// holds it).
pub struct OnlyAtTheDoor;

impl Owners for OnlyAtTheDoor {
    fn check(&self, _sender: &str) -> BoxFuture<'_, Result<(), Denied>> {
        Box::pin(async { Err(Denied::AtTheDoor) })
    }
}

/// Whoever can say whether the connection `sender` is an owner.
pub trait Owners: Send + Sync {
    fn check(&self, sender: &str) -> BoxFuture<'_, Result<(), Denied>>;
}

/// Every program is an owner. Only for the tests of the programs that talk to a service: the
/// service itself is never run with it.
pub struct Everyone;

impl Owners for Everyone {
    fn check(&self, _sender: &str) -> BoxFuture<'_, Result<(), Denied>> {
        Box::pin(async { Ok(()) })
    }
}

/// Whether the process `pid`, under the `/proc` at `proc`, runs a file named in `names` that
/// belongs to `trusted`.
pub fn of_process(proc: &Path, pid: u32, trusted: u32, names: &[&str]) -> Result<(), Denied> {
    let link = proc.join(pid.to_string()).join("exe");
    let target = std::fs::read_link(&link).map_err(|error| unread(pid, "its link", &error))?;
    let shown = target.display().to_string();
    if !is_named_like_an_owner(&target, names) {
        return Err(Denied::NotOwner(shown));
    }
    // The file that runs, opened through the link, and the folder it is in.
    let file = File::open(&link).map_err(|error| unread(pid, "its file", &error))?;
    let file = file
        .metadata()
        .map_err(|error| unread(pid, "its file", &error))?;
    // The link says where the file is in the namespace of the process, which may be one of its
    // own with another file mounted there. What is at that path here must be the file that runs.
    let there = std::fs::symlink_metadata(&target).map_err(|_| Denied::NotOwner(shown.clone()))?;
    if (there.dev(), there.ino()) != (file.dev(), file.ino()) {
        return Err(Denied::NotOwner(shown));
    }
    let folder = target.parent().map(Path::to_owned).unwrap_or_default();
    let folder = std::fs::metadata(folder).map_err(|_| Denied::NotOwner(shown.clone()))?;
    if is_kept(file.uid(), file.mode(), trusted) && is_kept(folder.uid(), folder.mode(), trusted) {
        Ok(())
    } else {
        Err(Denied::NotOwner(shown))
    }
}

/// A process whose file could not be read, with what failed said on stderr (where the probe is
/// outside the sandbox of its service, that is the journal of the probe's unit).
fn unread(pid: u32, what: &str, error: &std::io::Error) -> Denied {
    eprintln!(
        "sysdeck-owners: pid {pid} could not be told: {what} {}",
        cause_of(error)
    );
    Denied::Unknown
}

/// Why a read of `/proc` failed, in words that tell a process that was gone (`ENOENT`, `ESRCH`)
/// from one that a sandbox or a private memory hides (`EACCES`, `EPERM`).
pub(crate) fn cause_of(error: &std::io::Error) -> &'static str {
    use std::io::ErrorKind;
    let gone = error.kind() == ErrorKind::NotFound
        || error.raw_os_error() == Some(rustix::io::Errno::SRCH.raw_os_error());
    if gone {
        "is gone (ENOENT or ESRCH)"
    } else if error.kind() == ErrorKind::PermissionDenied {
        "is not allowed to be read (EACCES or EPERM)"
    } else {
        "could not be read for another reason"
    }
}

/// The file name is one of the names. A binary that was replaced or removed while it runs has
/// ` (deleted)` after its name, which is no name of an owner: nothing is at its path any more, or
/// another file is, so it could not be told to be the file that runs.
fn is_named_like_an_owner(path: &Path, names: &[&str]) -> bool {
    let name = path.file_name().and_then(|name| name.to_str());
    name.is_some_and(|name| names.contains(&name))
}

/// Belongs to `trusted` and cannot be written by the group or by anyone else.
fn is_kept(owner: u32, mode: u32, trusted: u32) -> bool {
    owner == trusted && mode & OTHERS_WRITE == 0
}

/// What the answer says to a program that is refused.
pub fn reason(denied: &Denied) -> String {
    match denied {
        Denied::NotOwner(path) => format!("{path} is not a program of sysdeck"),
        Denied::Unknown => "the program could not be told".into(),
        Denied::AtTheDoor => {
            "the owners of this service come in at its door, not by the bus".into()
        }
    }
}

#[cfg(test)]
mod cause_tests;
#[cfg(test)]
mod probe_programs_tests;
#[cfg(test)]
mod probe_tests;
#[cfg(test)]
mod tests;
