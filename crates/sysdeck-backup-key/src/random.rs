//! Random bytes: the system's, behind a trait so that a test owns them.

use std::fs::File;
use std::io::Read;

use zeroize::Zeroizing;

use crate::{error::KeyError, secret::Secret};

pub trait RandomSource {
    fn fill(&mut self, bytes: &mut [u8]) -> Result<(), KeyError>;
}

/// `/dev/urandom`, which the kernel seeds before anything of ours runs.
pub struct Urandom;

impl RandomSource for Urandom {
    fn fill(&mut self, bytes: &mut [u8]) -> Result<(), KeyError> {
        File::open("/dev/urandom")
            .and_then(|mut file| file.read_exact(bytes))
            .map_err(|_| KeyError::Random)
    }
}

const KEY_BYTES: usize = 32;
const HEX: &[u8; 16] = b"0123456789abcdef";

/// The key of the repository: 32 random bytes, written as 64 lowercase hex digits (what the
/// library takes as a password). It is never shown: the only copy that a person ever sees is the
/// recovery key. The bytes and the text are wiped when they go out of scope.
pub fn system_key(random: &mut impl RandomSource) -> Result<Secret, KeyError> {
    let mut bytes = Zeroizing::new([0u8; KEY_BYTES]);
    random.fill(&mut bytes[..])?;
    let mut text = Vec::with_capacity(KEY_BYTES * 2);
    for byte in bytes.iter() {
        text.push(hex(byte >> 4)?);
        text.push(hex(byte & 0x0f)?);
    }
    Secret::new(text)
}

/// The digit of half a byte.
fn hex(half: u8) -> Result<u8, KeyError> {
    HEX.get(usize::from(half))
        .copied()
        .ok_or(KeyError::Invalid("a hex digit is 0 to 15"))
}
