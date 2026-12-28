//! Reading what the worker puts on the input: the environment of the session, and, when asked
//! (`--keep-input`), **only** that: whatever follows it is left on the input for the program that
//! is started, which is how a secret reaches a helper without being an argument, a variable or a
//! file. This program never reads, holds or passes on what follows the environment.

use std::{
    io::{self, Read},
    os::fd::AsFd,
};

use crate::{Error, MAX_ENV_BYTES};

/// The environment, to the end of the input. One byte more than the most it may be is read, to
/// tell a list that fits from one that is too long.
pub fn read_to_end(reader: impl Read) -> Result<Vec<u8>, Error> {
    let mut environment = Vec::new();
    reader
        .take((MAX_ENV_BYTES as u64).saturating_add(1))
        .read_to_end(&mut environment)
        .map_err(Error::step("reading the environment"))?;
    if environment.len() > MAX_ENV_BYTES {
        return Err(Error::Environment("it is longer than it may be"));
    }
    Ok(environment)
}

/// The environment, up to its terminator: an empty entry, that is, a NUL where an entry would
/// start. **Nothing past the terminator is read**: `reader` must not buffer (a buffer would take
/// what follows), so this is meant for [`Unbuffered`] and not for `std::io::stdin()`.
pub fn read_until_terminator(mut reader: impl Read) -> Result<Vec<u8>, Error> {
    let mut environment = Vec::new();
    let mut byte = [0_u8; 1];
    loop {
        match reader.read(&mut byte) {
            Ok(0) => return Err(Error::Environment("it ends without its terminator")),
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(Error::Step("reading the environment", error)),
        }
        // A NUL ends an entry, and one where an entry would start is the terminator.
        if byte[0] == 0 && environment.last().is_none_or(|&last| last == 0) {
            return Ok(environment);
        }
        environment.push(byte[0]);
        if environment.len() > MAX_ENV_BYTES {
            return Err(Error::Environment("it is longer than it may be"));
        }
    }
}

/// The input of the process, read straight from its descriptor: `std::io::stdin()` keeps a buffer,
/// and a buffer takes more than was asked for.
pub struct Unbuffered<F: AsFd>(pub F);

impl Unbuffered<io::Stdin> {
    pub fn stdin() -> Self {
        Self(io::stdin())
    }
}

impl<F: AsFd> Read for Unbuffered<F> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        nix::unistd::read(self.0.as_fd(), buffer).map_err(io::Error::from)
    }
}

#[cfg(test)]
mod tests;
