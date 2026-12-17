//! The primitives: random bytes, Argon2id, and XChaCha20-Poly1305. Nothing here knows what a
//! vault is; keys are `Zeroizing` and nothing prints them.

use argon2::{Algorithm, Argon2, Params as ArgonParams, Version};
use chacha20poly1305::{
    Key as AeadKey, KeyInit, XChaCha20Poly1305, XNonce,
    aead::{Aead, Payload},
};
use zeroize::Zeroizing;

use crate::limits::*;

pub const KEY_LEN: usize = 32;
pub const NONCE_LEN: usize = 24;
pub const SALT_LEN: usize = 16;
pub const TAG_LEN: usize = 16;

/// A key of 256 bits, wiped when dropped.
pub type Key = Zeroizing<[u8; KEY_LEN]>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The system gave no random numbers.
    Random,
    /// What was asked of the derivation is outside what is taken.
    Params,
    /// What was read is not whole, or was changed, or the key is not the one.
    Open,
}

/// The cost of deriving a key from a password.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Params {
    pub memory_kib: u32,
    pub passes: u32,
    pub lanes: u32,
}

impl Default for Params {
    fn default() -> Self {
        Self {
            memory_kib: DEFAULT_MEMORY_KIB,
            passes: DEFAULT_PASSES,
            lanes: DEFAULT_LANES,
        }
    }
}

impl Params {
    /// Whether these are within what is taken: not less than the library needs, not more than a
    /// file may ask for.
    pub fn is_taken(&self) -> bool {
        (1..=MAX_LANES).contains(&self.lanes)
            && (1..=MAX_PASSES).contains(&self.passes)
            && (MIN_MEMORY_KIB..=MAX_MEMORY_KIB).contains(&self.memory_kib)
            && self.memory_kib >= 8 * self.lanes
    }
}

pub fn random<const N: usize>() -> Result<[u8; N], Error> {
    let mut bytes = [0_u8; N];
    getrandom::fill(&mut bytes).map_err(|_| Error::Random)?;
    Ok(bytes)
}

/// The key that `password` and `salt` make with Argon2id and these parameters.
pub fn derive(password: &[u8], salt: &[u8; SALT_LEN], params: Params) -> Result<Key, Error> {
    if !params.is_taken() {
        return Err(Error::Params);
    }
    let argon = ArgonParams::new(
        params.memory_kib,
        params.passes,
        params.lanes,
        Some(KEY_LEN),
    )
    .map_err(|_| Error::Params)?;
    let mut key = Zeroizing::new([0_u8; KEY_LEN]);
    Argon2::new(Algorithm::Argon2id, Version::V0x13, argon)
        .hash_password_into(password, salt, key.as_mut())
        .map_err(|_| Error::Params)?;
    Ok(key)
}

fn cipher(key: &Key) -> XChaCha20Poly1305 {
    XChaCha20Poly1305::new(&AeadKey::from(**key))
}

/// `plain` encrypted under `key`, with `nonce`; `aad` is not hidden but must be the same to open.
pub fn seal(
    key: &Key,
    nonce: &[u8; NONCE_LEN],
    aad: &[u8],
    plain: &[u8],
) -> Result<Vec<u8>, Error> {
    cipher(key)
        .encrypt(&XNonce::from(*nonce), Payload { msg: plain, aad })
        .map_err(|_| Error::Open)
}

/// What `seal` made, opened; the plain text is wiped when dropped. A wrong key, a changed byte,
/// a changed `aad` or a text that is too short are all `Error::Open`.
pub fn open(
    key: &Key,
    nonce: &[u8; NONCE_LEN],
    aad: &[u8],
    sealed: &[u8],
) -> Result<Zeroizing<Vec<u8>>, Error> {
    if sealed.len() < TAG_LEN {
        return Err(Error::Open);
    }
    cipher(key)
        .decrypt(&XNonce::from(*nonce), Payload { msg: sealed, aad })
        .map(Zeroizing::new)
        .map_err(|_| Error::Open)
}

#[cfg(test)]
pub(crate) mod tests;
