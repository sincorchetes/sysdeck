//! Secrets in pipes: what comes in is read, bounded, from a descriptor that the caller wrote and
//! closed; what goes out is written whole into a pipe whose read end is handed over. A message
//! would hand a secret to the bus daemon, which holds a copy that nobody wipes.

use std::{
    fs::File,
    io::{Read, Write},
    os::fd::OwnedFd,
};

use rustix::pipe::{PipeFlags, pipe_with};
use zeroize::Zeroizing;

/// The most a secret may be: the same as the vault takes (`sysdeck_vault::limits::MAX_SECRET`,
/// which `sysdeck-keyringd` checks this against).
pub const MAX_SECRET: usize = 64 * 1024;

/// More than any password or note: a pipe holds this much without anyone reading it, so the
/// service never waits on a caller to take what it writes.
const MOST: usize = 64 * 1024;

#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    /// More than a secret may be.
    TooLong,
    /// Not text.
    NotText,
    Io,
}

/// What the descriptor holds, to its end, as text.
pub fn take(fd: OwnedFd) -> Result<Zeroizing<String>, Refused> {
    let mut bytes = Zeroizing::new(Vec::new());
    File::from(fd)
        .take((MAX_SECRET as u64).saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|_| Refused::Io)?;
    if bytes.len() > MAX_SECRET {
        return Err(Refused::TooLong);
    }
    let text = std::str::from_utf8(&bytes).map_err(|_| Refused::NotText)?;
    Ok(Zeroizing::new(text.to_owned()))
}

/// What the descriptor holds, to its end, as bytes, if it is at most `most`.
pub fn take_up_to(fd: OwnedFd, most: usize) -> Result<Zeroizing<Vec<u8>>, Refused> {
    let mut bytes = Zeroizing::new(Vec::new());
    File::from(fd)
        .take((most as u64).saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|_| Refused::Io)?;
    if bytes.len() > most {
        return Err(Refused::TooLong);
    }
    Ok(bytes)
}

/// The read end of a pipe that is filled by a thread of its own, for what is more than a pipe
/// holds: the bytes are written while the other end reads, and wiped when they are all written.
pub fn stream(bytes: Zeroizing<Vec<u8>>) -> Result<OwnedFd, Refused> {
    let (read, write) = pipe_with(PipeFlags::CLOEXEC).map_err(|_| Refused::Io)?;
    std::thread::spawn(move || {
        let _ = File::from(write).write_all(&bytes);
    });
    Ok(read)
}

/// The read end of a pipe that holds `secret` and is already closed at the other end.
pub fn give(secret: &str) -> Result<OwnedFd, Refused> {
    if secret.len() > MOST {
        return Err(Refused::TooLong);
    }
    let (read, write) = pipe_with(PipeFlags::CLOEXEC).map_err(|_| Refused::Io)?;
    File::from(write)
        .write_all(secret.as_bytes())
        .map_err(|_| Refused::Io)?;
    Ok(read)
}

#[cfg(test)]
mod tests;
