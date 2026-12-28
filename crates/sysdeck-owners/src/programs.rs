//! Which program a process runs, for any program and not only the owners: the path of its file
//! and the SHA-256 of what the file holds. The Secret Service of the keyring tells programs apart
//! by it (a program is its executable and what that file holds, so a binary that was replaced is
//! another program).
//!
//! It is read here, by the probe, which is outside the Landlock domain of the service. The file
//! is opened **once** and the path and the hash are of that one open file, so that nothing can be
//! swapped between one and the other. What is read is bounded in size before a byte is read, and
//! in time.

use std::{
    fs::File,
    io::{self, Read},
    os::fd::AsRawFd,
    path::Path,
    time::{Duration, Instant},
};

use sha2::{Digest, Sha256};

/// Largest executable that is hashed; a bigger one is a program that cannot be told.
pub const MOST_EXECUTABLE: u64 = 256 * 1024 * 1024;
/// Longest path that is kept. A longer one cannot be a grant: it would not fit the vault.
pub const MOST_PATH: usize = 512;
/// How long the probe may spend on one file before it gives up on it: 8 s as the programs are
/// installed. A build that is not optimized hashes many times slower and its files are many
/// times bigger (the tests hash their own binary, well over 100 MiB), so there, and only there,
/// it is a minute: on a machine that was busy, 8 s were not enough and the tests failed.
pub const BUDGET: Duration = Duration::from_secs(if cfg!(debug_assertions) { 60 } else { 8 });

/// A program: where its file is, and the SHA-256 of what the file holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    pub exe: String,
    pub hash: [u8; 32],
}

/// Why a program could not be told. Every one of them is a no.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unidentified {
    /// The process is gone, or whoever asks cannot be answered.
    Gone,
    /// Its executable cannot be read, has no path that can be kept, is too big or took too long.
    Unreadable,
}

/// The program of the process `pid`, under the `/proc` at `proc`.
pub fn identify(proc: &Path, pid: u32, budget: Duration) -> Result<Program, Unidentified> {
    identify_at_most(proc, pid, budget, MOST_EXECUTABLE)
}

/// The same for a file of no more than `most` bytes.
fn identify_at_most(
    proc: &Path,
    pid: u32,
    budget: Duration,
    most: u64,
) -> Result<Program, Unidentified> {
    let link = proc.join(pid.to_string()).join("exe");
    if let Err(error) = std::fs::symlink_metadata(&link) {
        return Err(match error.kind() {
            io::ErrorKind::NotFound => Unidentified::Gone,
            _ => Unidentified::Unreadable,
        });
    }
    // Opened by the link and once, so that what is named and what is hashed is the file that
    // runs, even if it was deleted or replaced since.
    let file = File::open(&link).map_err(|_| Unidentified::Unreadable)?;
    let size = file.metadata().map_err(|_| Unidentified::Unreadable)?.len();
    if size > most {
        return Err(Unidentified::Unreadable);
    }
    let path = std::fs::read_link(format!("/proc/self/fd/{}", file.as_raw_fd()))
        .map_err(|_| Unidentified::Unreadable)?;
    let exe = kept_path(&path)?;
    Ok(Program {
        exe,
        hash: hash_up_to(file, most, budget)?,
    })
}

/// The path as it is kept and shown: text, with no control character, and not longer than a grant
/// can hold.
pub fn kept_path(path: &Path) -> Result<String, Unidentified> {
    let text = path.to_str().ok_or(Unidentified::Unreadable)?;
    if text.is_empty() || text.len() > MOST_PATH || text.chars().any(char::is_control) {
        return Err(Unidentified::Unreadable);
    }
    Ok(text.to_owned())
}

/// The SHA-256 of what the file holds, if it holds no more than `most` bytes and it is read in
/// less than `budget`. A file that grows while it is read is stopped at one byte over.
pub fn hash_up_to(file: File, most: u64, budget: Duration) -> Result<[u8; 32], Unidentified> {
    let started = Instant::now();
    let mut hasher = Sha256::new();
    let mut buffer = vec![0_u8; 64 * 1024];
    let mut reader = file.take(most + 1);
    let mut seen = 0_u64;
    loop {
        if started.elapsed() > budget {
            return Err(Unidentified::Unreadable);
        }
        let read = reader
            .read(&mut buffer)
            .map_err(|_| Unidentified::Unreadable)?;
        if read == 0 {
            break;
        }
        seen += read as u64;
        hasher.update(&buffer[..read]);
    }
    if seen > most {
        return Err(Unidentified::Unreadable);
    }
    Ok(hasher.finalize().into())
}

#[cfg(test)]
#[path = "programs_tests.rs"]
mod tests;
