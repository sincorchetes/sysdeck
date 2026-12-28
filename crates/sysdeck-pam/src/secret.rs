//! What the user typed to prove who they are, held so that it can be wiped.
//!
//! The rules that make a password not linger, each one a way another project leaked it:
//! - **A fixed capacity, on the heap.** A `Vec` that grows copies its content to a new block and
//!   frees the old one untouched; a buffer that is a field of a struct is copied by every move.
//!   Here the block is allocated once, zeroed, at its full size, and a move copies only the
//!   pointer to it.
//! - **Wiped on drop and on [`Secret::clear`]**, the whole block and not just the used part, with
//!   a write the compiler may not remove ([`crate::wipe`]).
//! - **Never printed** (`Debug` shows no content), never cloned and never turned into a `String`:
//!   what it holds is bytes, because PAM's answers are not always UTF-8.

use std::{
    fmt,
    io::{self, Read},
};

use crate::wipe::wipe;

/// The longest secret held, in bytes: `PAM_MAX_RESP_SIZE` of Linux-PAM. `pam_unix` cuts a longer
/// password to this length without saying so, so one that is longer is refused here and not
/// checked as another, shorter one.
pub const MAX_SECRET: usize = 512;

/// More bytes than [`MAX_SECRET`] were given.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TooLong;

pub struct Secret {
    block: Box<[u8]>,
    len: usize,
}

impl Secret {
    pub fn new() -> Self {
        Self {
            // `vec![0; n]` asks for zeroed memory directly: there is no temporary to leave behind.
            block: vec![0; MAX_SECRET].into_boxed_slice(),
            len: 0,
        }
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, TooLong> {
        let mut secret = Self::new();
        secret.extend(bytes)?;
        Ok(secret)
    }

    /// Reads exactly `len` bytes from `reader` straight into a new secret, with no buffer of
    /// ours in between. `reader` must not buffer either (a `BufReader` would keep a copy). If the
    /// read fails, what was read goes with the secret, which is wiped when dropped.
    pub fn read_from(reader: &mut impl Read, len: usize) -> io::Result<Self> {
        if len > MAX_SECRET {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "longer than a secret may be",
            ));
        }
        let mut secret = Self::new();
        // `len` is no more than the block, checked above.
        let room = secret.block.get_mut(..len).ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidInput, "longer than a secret may be")
        })?;
        reader.read_exact(room)?;
        secret.len = len;
        Ok(secret)
    }

    pub fn as_bytes(&self) -> &[u8] {
        // `len` never passes the block. If it ever did, a build with assertions says so (the
        // tests), and one without gives no secret, which lets nobody in.
        debug_assert!(
            self.len <= self.block.len(),
            "a secret longer than its block"
        );
        self.block.get(..self.len).unwrap_or_default()
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn push(&mut self, byte: u8) -> Result<(), TooLong> {
        self.extend(&[byte])
    }

    /// Adds `bytes`, all of them or none: a secret that did not fit is left as it was.
    pub fn extend(&mut self, bytes: &[u8]) -> Result<(), TooLong> {
        let end = self.len.checked_add(bytes.len()).ok_or(TooLong)?;
        if end > MAX_SECRET {
            return Err(TooLong);
        }
        self.block
            .get_mut(self.len..end)
            .ok_or(TooLong)?
            .copy_from_slice(bytes);
        self.len = end;
        Ok(())
    }

    /// Keeps the first `len` bytes and wipes the rest, as when a character is erased. A `len`
    /// past the end changes nothing.
    pub fn truncate(&mut self, len: usize) {
        let len = len.min(self.len);
        if let Some(rest) = self.block.get_mut(len..self.len) {
            wipe(rest);
        }
        self.len = len;
    }

    /// Wipes the whole block, so the secret can be typed again or dropped.
    pub fn clear(&mut self) {
        wipe(&mut self.block);
        self.len = 0;
    }
}

impl Default for Secret {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Secret {
    fn drop(&mut self) {
        self.clear();
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(..)")
    }
}

#[cfg(test)]
mod tests;
