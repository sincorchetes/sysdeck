//! A slot holds the master key of a vault, wrapped under a key that a password makes. A vault
//! has up to `MAX_SLOTS` of them (login, own password, recovery), each opening the same body.

use zeroize::Zeroizing;

use crate::crypto::{self, Error, KEY_LEN, Key, NONCE_LEN, Params, SALT_LEN, TAG_LEN};

/// Bytes of a slot in the file: kind, three parameters, salt, nonce, the wrapped key.
pub const SIZE: usize = 1 + 12 + SALT_LEN + NONCE_LEN + KEY_LEN + TAG_LEN;
const AAD_LEN: usize = 1 + 12 + SALT_LEN;

/// What opens the slot: the password of the login, one the user chose for the keyring, or the
/// recovery phrase.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Login,
    Own,
    Recovery,
}

impl Kind {
    fn byte(self) -> u8 {
        match self {
            Self::Login => 1,
            Self::Own => 2,
            Self::Recovery => 3,
        }
    }

    fn from_byte(byte: u8) -> Option<Self> {
        match byte {
            1 => Some(Self::Login),
            2 => Some(Self::Own),
            3 => Some(Self::Recovery),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Slot {
    pub kind: Kind,
    params: Params,
    salt: [u8; SALT_LEN],
    nonce: [u8; NONCE_LEN],
    wrapped: [u8; KEY_LEN + TAG_LEN],
}

impl Slot {
    /// A slot that `password` opens and that holds `master`.
    pub fn create(
        kind: Kind,
        password: &[u8],
        master: &Key,
        params: Params,
    ) -> Result<Self, Error> {
        let salt = crypto::random::<SALT_LEN>()?;
        let nonce = crypto::random::<NONCE_LEN>()?;
        let wrapping = crypto::derive(password, &salt, params)?;
        let aad = aad(kind, params, &salt);
        let sealed = crypto::seal(&wrapping, &nonce, &aad, master.as_ref())?;
        let wrapped = sealed.try_into().map_err(|_| Error::Open)?;
        Ok(Self {
            kind,
            params,
            salt,
            nonce,
            wrapped,
        })
    }

    /// The master key, if `password` is the one of this slot.
    pub fn open(&self, password: &[u8]) -> Result<Key, Error> {
        let wrapping = crypto::derive(password, &self.salt, self.params)?;
        let aad = aad(self.kind, self.params, &self.salt);
        let plain = crypto::open(&wrapping, &self.nonce, &aad, &self.wrapped)?;
        let key: [u8; KEY_LEN] = plain.as_slice().try_into().map_err(|_| Error::Open)?;
        Ok(Zeroizing::new(key))
    }

    pub fn encode(&self) -> [u8; SIZE] {
        let mut out = [0_u8; SIZE];
        out[..AAD_LEN].copy_from_slice(&aad(self.kind, self.params, &self.salt));
        let rest = &mut out[AAD_LEN..];
        rest[..NONCE_LEN].copy_from_slice(&self.nonce);
        rest[NONCE_LEN..].copy_from_slice(&self.wrapped);
        out
    }

    /// A slot read from a file. A kind that is unknown or parameters that are not taken are an
    /// error here, before anything is derived from them.
    pub fn decode(bytes: &[u8; SIZE]) -> Result<Self, Error> {
        let kind = Kind::from_byte(bytes[0]).ok_or(Error::Open)?;
        let params = Params {
            memory_kib: word(bytes, 1),
            passes: word(bytes, 5),
            lanes: word(bytes, 9),
        };
        if !params.is_taken() {
            return Err(Error::Params);
        }
        let salt = array(&bytes[13..13 + SALT_LEN]);
        let rest = &bytes[AAD_LEN..];
        Ok(Self {
            kind,
            params,
            salt,
            nonce: array(&rest[..NONCE_LEN]),
            wrapped: array(&rest[NONCE_LEN..]),
        })
    }
}

fn aad(kind: Kind, params: Params, salt: &[u8; SALT_LEN]) -> [u8; AAD_LEN] {
    let mut out = [0_u8; AAD_LEN];
    out[0] = kind.byte();
    out[1..5].copy_from_slice(&params.memory_kib.to_le_bytes());
    out[5..9].copy_from_slice(&params.passes.to_le_bytes());
    out[9..13].copy_from_slice(&params.lanes.to_le_bytes());
    out[13..].copy_from_slice(salt);
    out
}

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(array(&bytes[at..at + 4]))
}

fn array<const N: usize>(bytes: &[u8]) -> [u8; N] {
    let mut out = [0_u8; N];
    out.copy_from_slice(bytes);
    out
}

#[cfg(test)]
mod tests;
