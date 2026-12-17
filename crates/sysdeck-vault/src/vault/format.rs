//! The bytes of the file: the header (magic, version, slots) is what the body is bound to, so
//! changing a slot or the version breaks the body too.

use zeroize::Zeroizing;

use super::Error;
use crate::{
    crypto::{self, Key, NONCE_LEN},
    entry::{self, Entry},
    limits::*,
    slot::{self, Slot},
};

const MAGIC: &[u8; 8] = b"SYSDKVLT";
const VERSION: u16 = 1;
const FIXED: usize = MAGIC.len() + 2 + 1;

/// The file cut in its parts, none of them copied.
pub struct Parts<'a> {
    pub header: &'a [u8],
    pub slots: Vec<Slot>,
    pub nonce: [u8; NONCE_LEN],
    pub sealed: &'a [u8],
}

pub fn split(bytes: &[u8]) -> Result<Parts<'_>, Error> {
    if bytes.len() > MAX_FILE || bytes.len() < FIXED || &bytes[..MAGIC.len()] != MAGIC {
        return Err(Error::Format);
    }
    let version = u16::from_le_bytes([bytes[8], bytes[9]]);
    let count = usize::from(bytes[10]);
    if version != VERSION || count == 0 || count > MAX_SLOTS {
        return Err(Error::Format);
    }
    let header_len = FIXED + count * slot::SIZE;
    let body_at = header_len + NONCE_LEN + 4;
    if bytes.len() < body_at {
        return Err(Error::Format);
    }
    let mut slots = Vec::with_capacity(count);
    let (chunks, _) = bytes[FIXED..header_len].as_chunks::<{ slot::SIZE }>();
    for chunk in chunks {
        slots.push(Slot::decode(chunk).map_err(|_| Error::Format)?);
    }
    let mut nonce = [0_u8; NONCE_LEN];
    nonce.copy_from_slice(&bytes[header_len..header_len + NONCE_LEN]);
    let len_at = header_len + NONCE_LEN;
    let declared = u32::from_le_bytes([
        bytes[len_at],
        bytes[len_at + 1],
        bytes[len_at + 2],
        bytes[len_at + 3],
    ]);
    let sealed = &bytes[body_at..];
    if usize::try_from(declared).ok() != Some(sealed.len()) {
        return Err(Error::Format);
    }
    Ok(Parts {
        header: &bytes[..header_len],
        slots,
        nonce,
        sealed,
    })
}

pub fn join(
    master: &Key,
    slots: &[Slot],
    entries: &[Entry],
    nonce: &[u8; NONCE_LEN],
) -> Result<Vec<u8>, Error> {
    let mut out = Vec::with_capacity(FIXED + slots.len() * slot::SIZE + NONCE_LEN + 4);
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&VERSION.to_le_bytes());
    out.push(u8::try_from(slots.len()).map_err(|_| Error::Full)?);
    for slot in slots {
        out.extend_from_slice(&slot.encode());
    }
    let plain = Zeroizing::new(serde_json::to_vec(entries).map_err(|_| Error::Format)?);
    let sealed = crypto::seal(master, nonce, &out, &plain)?;
    out.extend_from_slice(nonce);
    let length = u32::try_from(sealed.len()).map_err(|_| Error::Full)?;
    out.extend_from_slice(&length.to_le_bytes());
    out.extend_from_slice(&sealed);
    if out.len() > MAX_FILE {
        return Err(Error::Full);
    }
    Ok(out)
}

/// The entries of an opened body: each one is checked again, as the file may have been made by
/// something else than this library.
pub fn entries(plain: &[u8]) -> Result<Vec<Entry>, Error> {
    let entries: Vec<Entry> = serde_json::from_slice(plain).map_err(|_| Error::Format)?;
    if entries.len() > MAX_ENTRIES {
        return Err(Error::Format);
    }
    let mut seen = std::collections::BTreeSet::new();
    for entry in &entries {
        entry::Entry::check(entry).map_err(|_| Error::Format)?;
        if !seen.insert(entry.id.as_str()) {
            return Err(Error::Format);
        }
    }
    Ok(entries)
}
