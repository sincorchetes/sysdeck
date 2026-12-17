//! Which programs of sysdeck may call a service of the session (the keyring, the clipboard): the
//! installed ones, found out by the daemon of the bus and by `/proc`, never by what a program
//! says of itself.
//!
//! An owner is a file named like one of the names the service lists that **belongs to root and
//! that nobody else can write**, in a folder that is the same. A program of the user cannot make
//! such a file, so it cannot become an owner by copying itself or by being named `sysdeck`.

#![forbid(unsafe_code)]

use std::{fs::File, os::unix::fs::MetadataExt, path::Path};

use futures_util::future::BoxFuture;
use zbus::{Connection, fdo::DBusProxy, names::BusName};

/// The user that must own an owner's file and its folder.
const ROOT: u32 = 0;
/// What the kernel adds to the link of an executable that was replaced or removed while it runs.
const DELETED: &str = " (deleted)";
/// The bits of a mode that let the group or anyone else write.
const OTHERS_WRITE: u32 = 0o022;

/// Why a program is not an owner.
#[derive(Debug, PartialEq, Eq)]
pub enum Denied {
    /// It is a program that is not one of ours, or one that anybody could have written.
    NotOwner(String),
    /// The process is gone, or this sandbox cannot see it.
    Unknown,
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

/// The daemon of the session bus, and the `/proc` of this machine, with the names of the
/// executables that are owners.
pub struct OnTheBus {
    connection: Connection,
    names: &'static [&'static str],
}

impl OnTheBus {
    pub fn new(connection: Connection, names: &'static [&'static str]) -> Self {
        Self { connection, names }
    }
}

impl Owners for OnTheBus {
    fn check(&self, sender: &str) -> BoxFuture<'_, Result<(), Denied>> {
        let sender = sender.to_owned();
        Box::pin(async move {
            let name = BusName::try_from(sender.as_str()).map_err(|_| Denied::Unknown)?;
            let bus = DBusProxy::new(&self.connection)
                .await
                .map_err(|_| Denied::Unknown)?;
            let pid = bus
                .get_connection_unix_process_id(name)
                .await
                .map_err(|_| Denied::Unknown)?;
            of_process(Path::new("/proc"), pid, ROOT, self.names)
        })
    }
}

/// Whether the process `pid`, under the `/proc` at `proc`, runs a file named in `names` that
/// belongs to `trusted`.
pub fn of_process(proc: &Path, pid: u32, trusted: u32, names: &[&str]) -> Result<(), Denied> {
    let link = proc.join(pid.to_string()).join("exe");
    let target = std::fs::read_link(&link).map_err(|_| Denied::Unknown)?;
    let shown = target.display().to_string();
    if !is_named_like_an_owner(&target, names) {
        return Err(Denied::NotOwner(shown));
    }
    // The file that runs, opened through the link, and the folder it is in.
    let file = File::open(&link).map_err(|_| Denied::Unknown)?;
    let file = file.metadata().map_err(|_| Denied::Unknown)?;
    let folder = target.parent().map(Path::to_owned).unwrap_or_default();
    let folder = std::fs::metadata(folder).map_err(|_| Denied::NotOwner(shown.clone()))?;
    if is_kept(file.uid(), file.mode(), trusted) && is_kept(folder.uid(), folder.mode(), trusted) {
        Ok(())
    } else {
        Err(Denied::NotOwner(shown))
    }
}

/// The file name is one of the names, ignoring what the kernel adds to a replaced binary.
fn is_named_like_an_owner(path: &Path, names: &[&str]) -> bool {
    let name = path.file_name().and_then(|name| name.to_str());
    name.map(|name| name.strip_suffix(DELETED).unwrap_or(name))
        .is_some_and(|name| names.contains(&name))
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
    }
}

#[cfg(test)]
mod tests;
