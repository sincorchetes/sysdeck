//! Reading an OpenPGP public key far enough to say **which** key it is, and writing it again.
//!
//! The file is untrusted. It must hold exactly **one** primary public key: a file with two would
//! have one fingerprint confirmed and another key trusted too. Private keys, unknown packets,
//! partial lengths and anything after the armor are refused. Only version 4 keys are taken (what
//! RPM and apt repositories use), whose fingerprint is the SHA-1 that RFC 4880 defines.

use std::fmt;

use base64::{Engine, engine::general_purpose::STANDARD};
use sha1::{Digest, Sha1};

/// Largest key file taken.
pub const MAX_KEY: usize = 64 * 1024;

const BEGIN: &str = "-----BEGIN PGP PUBLIC KEY BLOCK-----";
const END: &str = "-----END PGP PUBLIC KEY BLOCK-----";

const SIGNATURE: u8 = 2;
const PUBLIC_KEY: u8 = 6;
const TRUST: u8 = 12;
const USER_ID: u8 = 13;
const PUBLIC_SUBKEY: u8 = 14;
const USER_ATTRIBUTE: u8 = 17;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyError {
    TooBig,
    NotAKey,
    /// More than one primary key.
    SeveralKeys,
    /// A private key must never be handed over.
    Private,
    /// A version other than 4.
    Version,
}

impl fmt::Display for KeyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::TooBig => "the key file is too big",
            Self::NotAKey => "this is not an OpenPGP public key",
            Self::SeveralKeys => "the file holds more than one key",
            Self::Private => "the file holds a private key",
            Self::Version => "only version 4 keys are taken",
        })
    }
}

impl std::error::Error for KeyError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Key {
    packets: Vec<u8>,
    fingerprint: [u8; 20],
}

impl Key {
    /// A key from a file, armored or binary.
    pub fn read(file: &[u8]) -> Result<Self, KeyError> {
        if file.len() > MAX_KEY {
            return Err(KeyError::TooBig);
        }
        let packets = match std::str::from_utf8(file) {
            Ok(text) if text.trim_start().starts_with(BEGIN) => dearmor(text.trim())?,
            _ => file.to_vec(),
        };
        let fingerprint = fingerprint_of(&packets)?;
        Ok(Self {
            packets,
            fingerprint,
        })
    }

    /// The fingerprint in hexadecimal, in groups of four, as vendors publish it.
    pub fn fingerprint(&self) -> String {
        let hex: String = self
            .fingerprint
            .iter()
            .map(|b| format!("{b:02X}"))
            .collect();
        hex.as_bytes()
            .chunks(4)
            .map(|c| String::from_utf8_lossy(c).into_owned())
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// The key as an armored file made from its packets.
    pub fn armored(&self) -> String {
        let body = STANDARD.encode(&self.packets);
        let mut text = format!("{BEGIN}\n\n");
        for line in body.as_bytes().chunks(64) {
            text.push_str(&String::from_utf8_lossy(line));
            text.push('\n');
        }
        let crc = crc24(&self.packets).to_be_bytes();
        text.push_str(&format!("={}\n{END}\n", STANDARD.encode(&crc[1..])));
        text
    }
}

fn dearmor(text: &str) -> Result<Vec<u8>, KeyError> {
    let inside = text
        .strip_prefix(BEGIN)
        .and_then(|t| t.strip_suffix(END))
        .ok_or(KeyError::NotAKey)?;
    let mut lines = inside.lines().map(str::trim).skip(1);
    // Armor headers, if any, end at the first empty line.
    for line in lines.by_ref() {
        if line.is_empty() {
            break;
        }
        if !line.contains(": ") {
            return Err(KeyError::NotAKey);
        }
    }
    let mut body = String::new();
    let mut lines = lines.filter(|l| !l.is_empty());
    for line in lines.by_ref() {
        // The checksum ends the data.
        if line.starts_with('=') {
            break;
        }
        body.push_str(line);
    }
    if lines.next().is_some() {
        return Err(KeyError::NotAKey);
    }
    STANDARD.decode(body).map_err(|_| KeyError::NotAKey)
}

/// The next packet as its tag and body, and what is left.
fn packet(data: &[u8]) -> Option<(u8, &[u8], &[u8])> {
    let (&head, rest) = data.split_first()?;
    if head & 0x80 == 0 {
        return None;
    }
    let (tag, length, rest) = if head & 0x40 != 0 {
        let (&first, rest) = rest.split_first()?;
        let (length, rest) = match first {
            0..=191 => (usize::from(first), rest),
            192..=223 => {
                let (&second, rest) = rest.split_first()?;
                let length = (usize::from(first).saturating_sub(192) << 8)
                    .saturating_add(usize::from(second))
                    .saturating_add(192);
                (length, rest)
            }
            255 => big_endian(rest, 4)?,
            // A partial length: not for a key.
            _ => return None,
        };
        (head & 0x3f, length, rest)
    } else {
        let width = match head & 0x03 {
            0 => 1,
            1 => 2,
            2 => 4,
            // An undetermined length.
            _ => return None,
        };
        let (length, rest) = big_endian(rest, width)?;
        ((head >> 2) & 0x0f, length, rest)
    };
    let (body, rest) = rest.split_at_checked(length)?;
    Some((tag, body, rest))
}

fn big_endian(data: &[u8], width: usize) -> Option<(usize, &[u8])> {
    let (bytes, rest) = data.split_at_checked(width)?;
    let value = bytes
        .iter()
        .fold(0_usize, |n, b| (n << 8) | usize::from(*b));
    Some((value, rest))
}

/// Walks every packet, and gives the fingerprint of the only primary key.
fn fingerprint_of(packets: &[u8]) -> Result<[u8; 20], KeyError> {
    let (tag, primary, mut rest) = packet(packets).ok_or(KeyError::NotAKey)?;
    match tag {
        PUBLIC_KEY => {}
        5 | 7 => return Err(KeyError::Private),
        _ => return Err(KeyError::NotAKey),
    }
    if primary.first() != Some(&4) {
        return Err(KeyError::Version);
    }
    while !rest.is_empty() {
        let (tag, _, after) = packet(rest).ok_or(KeyError::NotAKey)?;
        match tag {
            SIGNATURE | TRUST | USER_ID | PUBLIC_SUBKEY | USER_ATTRIBUTE => rest = after,
            PUBLIC_KEY => return Err(KeyError::SeveralKeys),
            5 | 7 => return Err(KeyError::Private),
            _ => return Err(KeyError::NotAKey),
        }
    }
    let length = u16::try_from(primary.len()).map_err(|_| KeyError::NotAKey)?;
    let mut hash = Sha1::new();
    hash.update([0x99]);
    hash.update(length.to_be_bytes());
    hash.update(primary);
    Ok(hash.finalize().into())
}

/// The checksum of the armor (RFC 4880, 6.1).
fn crc24(data: &[u8]) -> u32 {
    let mut crc: u32 = 0x00b7_04ce;
    for &byte in data {
        crc ^= u32::from(byte) << 16;
        for _ in 0..8 {
            crc <<= 1;
            if crc & 0x0100_0000 != 0 {
                crc ^= 0x0186_4cfb;
            }
        }
    }
    crc & 0x00ff_ffff
}

#[cfg(test)]
mod tests;
