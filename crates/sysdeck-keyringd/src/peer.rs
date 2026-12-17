//! Which program is on the other end of a connection of the bus: found out by the daemon of the
//! bus and by `/proc`, never by what the program says of itself. A program is its executable
//! and what that file holds, so a binary that was replaced is another program.

use std::{
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};

use futures_util::future::BoxFuture;
use sha2::{Digest, Sha256};
use zbus::{Connection, fdo::DBusProxy, names::BusName};

/// Largest executable that is hashed; a bigger one is a program that cannot be told.
pub const MOST_EXECUTABLE: u64 = 256 * 1024 * 1024;
/// Longest path that is kept. A longer one cannot be a grant: it would not fit the vault.
pub const MOST_PATH: usize = 512;

/// A program: where its file is, and the SHA-256 of what the file holds, in hexadecimal.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Program {
    pub exe: String,
    pub hash: String,
}

/// Why a program could not be told. Every one of them is a no.
#[derive(Debug, PartialEq, Eq)]
pub enum Unknown {
    /// The process is gone, or the bus does not know the connection.
    Gone,
    /// Its executable cannot be read, has no path that can be kept, or is too big to hash.
    Unreadable,
}

/// Whoever can say which program a connection is.
pub trait Peers: Send + Sync {
    fn identify(&self, sender: &str) -> BoxFuture<'_, Result<Program, Unknown>>;
}

/// The daemon of the session bus, and the `/proc` of this machine.
pub struct OnTheBus(pub Connection);

impl Peers for OnTheBus {
    fn identify(&self, sender: &str) -> BoxFuture<'_, Result<Program, Unknown>> {
        let sender = sender.to_owned();
        Box::pin(async move {
            let name = BusName::try_from(sender.as_str()).map_err(|_| Unknown::Gone)?;
            let bus = DBusProxy::new(&self.0).await.map_err(|_| Unknown::Gone)?;
            let pid = bus
                .get_connection_unix_process_id(name)
                .await
                .map_err(|error| {
                    eprintln!(
                        "sysdeck-keyringd: the bus does not know the process of {sender}: {error}"
                    );
                    Unknown::Gone
                })?;
            // Reading and hashing a file is not for the thread that answers the bus.
            let (done, result) = tokio::sync::oneshot::channel();
            std::thread::spawn(move || {
                let _ = done.send(of_process(Path::new("/proc"), pid));
            });
            result.await.map_err(|_| Unknown::Gone)?
        })
    }
}

/// Whether this process can tell the programs of its user apart. It cannot from a user namespace
/// of its own (what systemd makes for a user service that has `ProtectSystem` and the like): the
/// other processes of the user are out of reach there, `/proc/<pid>/exe` is refused, and every
/// program would be denied. In the namespace of the machine the map of users is the whole range.
pub fn can_tell_programs() -> bool {
    std::fs::read_to_string("/proc/self/uid_map").is_ok_and(|map| is_whole_map(&map))
}

fn is_whole_map(map: &str) -> bool {
    let mut lines = map.lines();
    let first = lines
        .next()
        .map(|line| line.split_whitespace().collect::<Vec<_>>());
    first.is_some_and(|fields| fields == ["0", "0", "4294967295"]) && lines.next().is_none()
}

/// The program of the process `pid`, under the `/proc` at `proc`.
pub fn of_process(proc: &Path, pid: u32) -> Result<Program, Unknown> {
    let link: PathBuf = proc.join(pid.to_string()).join("exe");
    let target = std::fs::read_link(&link).map_err(|error| {
        eprintln!("sysdeck-keyringd: the program of process {pid} cannot be read: {error}");
        Unknown::Gone
    })?;
    let exe = kept_path(&target)?;
    // Opened by the link and not by the path, so what is hashed is the file that runs, even if
    // it was deleted or replaced since.
    let file = File::open(&link).map_err(|_| Unknown::Unreadable)?;
    Ok(Program {
        exe,
        hash: hash_up_to(file, MOST_EXECUTABLE)?,
    })
}

/// The path as it is kept and shown: text, with no control character, and not longer than a grant
/// can hold.
fn kept_path(path: &Path) -> Result<String, Unknown> {
    let text = path.to_str().ok_or(Unknown::Unreadable)?;
    if text.is_empty() || text.len() > MOST_PATH || text.chars().any(char::is_control) {
        return Err(Unknown::Unreadable);
    }
    Ok(text.to_owned())
}

/// The SHA-256 of what the file holds, if it holds no more than `most` bytes. A file that grows
/// while it is read is stopped at one byte over.
fn hash_up_to(file: File, most: u64) -> Result<String, Unknown> {
    let mut hasher = Sha256::new();
    let mut buffer = vec![0_u8; 64 * 1024];
    let mut reader = file.take(most + 1);
    let mut seen = 0_u64;
    loop {
        let read = reader.read(&mut buffer).map_err(|_| Unknown::Unreadable)?;
        if read == 0 {
            break;
        }
        seen += read as u64;
        hasher.update(&buffer[..read]);
    }
    if seen > most {
        return Err(Unknown::Unreadable);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

#[cfg(test)]
mod tests;
