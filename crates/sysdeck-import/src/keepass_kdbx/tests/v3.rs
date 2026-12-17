//! A KDBX 3.1 file written by hand: the `keepass` crate only writes KDBX 4, and KeePass 2.x
//! (before 2.35) and many tools still write 3. AES-KDF, AES-256-CBC, no compression, and the
//! blocks that KDBX 3 hashes; the passwords are in clear in the XML (no protected values).

use std::sync::atomic::{AtomicU32, Ordering};

use aes::{
    Aes256,
    cipher::{BlockEncrypt, KeyInit, generic_array::GenericArray},
};
use sha2::{Digest, Sha256};

use super::MAGIC;

const AES_CIPHER: [u8; 16] = [
    0x31, 0xC1, 0xF2, 0xE6, 0xBF, 0x71, 0x43, 0x50, 0xBE, 0x58, 0x05, 0x21, 0x6A, 0xFC, 0x5A, 0xFF,
];

fn sha256(parts: &[&[u8]]) -> [u8; 32] {
    let mut hash = Sha256::new();
    for part in parts {
        hash.update(part);
    }
    hash.finalize().into()
}

fn encrypt_block(cipher: &Aes256, block: &mut [u8]) {
    cipher.encrypt_block(GenericArray::from_mut_slice(block));
}

/// The key that the password (and the key file, as KeePass hashes it) makes, after `rounds`.
fn transformed_key(composite: [u8; 32], seed: [u8; 32], rounds: u64) -> [u8; 32] {
    let cipher = Aes256::new(GenericArray::from_slice(&seed));
    let mut key = composite;
    for _ in 0..rounds {
        for half in key.chunks_mut(16) {
            encrypt_block(&cipher, half);
        }
    }
    sha256(&[&key])
}

/// AES-256-CBC with PKCS7, written with the block cipher alone.
fn cbc(key: &[u8; 32], iv: [u8; 16], plain: &[u8]) -> Vec<u8> {
    let cipher = Aes256::new(GenericArray::from_slice(key));
    let mut data = plain.to_vec();
    let pad = 16 - data.len() % 16;
    data.extend(std::iter::repeat_n(u8::try_from(pad).unwrap(), pad));
    let mut previous = iv;
    for block in data.chunks_mut(16) {
        for (byte, mask) in block.iter_mut().zip(previous) {
            *byte ^= mask;
        }
        encrypt_block(&cipher, block);
        previous.copy_from_slice(block);
    }
    data
}

fn field(out: &mut Vec<u8>, id: u8, data: &[u8]) {
    out.push(id);
    out.extend(u16::try_from(data.len()).unwrap().to_le_bytes());
    out.extend(data);
}

/// The blocks that KDBX 3 puts the XML in: index, hash and size, and an empty one at the end.
fn blocks(xml: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend(0u32.to_le_bytes());
    out.extend(sha256(&[xml]));
    out.extend(u32::try_from(xml.len()).unwrap().to_le_bytes());
    out.extend(xml);
    out.extend(1u32.to_le_bytes());
    out.extend([0; 32]);
    out.extend(0u32.to_le_bytes());
    out
}

/// The header of a file with `rounds` of AES-KDF, and nothing else, for the tests of the bounds.
pub(super) fn header_with_rounds(rounds: u64) -> Vec<u8> {
    let mut out = MAGIC.to_vec();
    out.extend([1, 0, 3, 0]);
    field(&mut out, 6, &rounds.to_le_bytes());
    field(&mut out, 0, b"\r\n\r\n");
    out
}

/// A whole file: the XML of `groups` under the key of `password` (and `key_file`, hashed whole,
/// which is what KeePass does with a key file that is not an XML one of 32 bytes).
pub(super) fn file(xml_root: &str, password: Option<&str>, key_file: Option<&[u8]>) -> Vec<u8> {
    let (master_seed, transform_seed, iv) = ([1u8; 32], [2u8; 32], [3u8; 16]);
    let (rounds, start) = (5u64, [4u8; 32]);
    let mut parts: Vec<[u8; 32]> = Vec::new();
    parts.extend(password.map(|p| sha256(&[p.as_bytes()])));
    parts.extend(key_file.map(|k| sha256(&[k])));
    let refs: Vec<&[u8]> = parts.iter().map(|p| p.as_slice()).collect();
    let composite = sha256(&refs);
    let key = sha256(&[
        &master_seed,
        &transformed_key(composite, transform_seed, rounds),
    ]);

    let mut out = MAGIC.to_vec();
    out.extend([1, 0, 3, 0]);
    field(&mut out, 2, &AES_CIPHER);
    field(&mut out, 3, &0u32.to_le_bytes());
    field(&mut out, 4, &master_seed);
    field(&mut out, 5, &transform_seed);
    field(&mut out, 6, &rounds.to_le_bytes());
    field(&mut out, 7, &iv);
    field(&mut out, 8, &[5u8; 32]);
    field(&mut out, 9, &start);
    field(&mut out, 10, &2u32.to_le_bytes());
    field(&mut out, 0, b"\r\n\r\n");

    let xml = format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?><KeePassFile><Meta><Generator>test</Generator></Meta><Root>{xml_root}</Root></KeePassFile>"
    );
    let mut plain = start.to_vec();
    plain.extend(blocks(xml.as_bytes()));
    out.extend(cbc(&key, iv, &plain));
    out
}

/// A new identifier (16 bytes in base64): the 16 bytes are the count of those made so far, and the
/// last two characters of 16 bytes in base64 are `==`.
fn uuid() -> String {
    static MADE: AtomicU32 = AtomicU32::new(1);
    let mut bytes = [0u8; 16];
    bytes[..4].copy_from_slice(&MADE.fetch_add(1, Ordering::Relaxed).to_le_bytes());
    let alphabet = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::new();
    for chunk in bytes.chunks(3) {
        let number = chunk
            .iter()
            .fold(0u32, |all, byte| all << 8 | u32::from(*byte))
            << (8 * (3 - chunk.len()));
        for at in 0..=chunk.len() {
            text.push(char::from(
                alphabet[(number >> (18 - 6 * at) & 63) as usize],
            ));
        }
    }
    text + "=="
}

/// A group of the XML, with an identifier of its own.
pub(super) fn group(name: &str, inside: &str) -> String {
    format!(
        "<Group><UUID>{}</UUID><Name>{name}</Name>{inside}</Group>",
        uuid()
    )
}

pub(super) fn entry(title: &str, user: &str, password: &str, url: &str) -> String {
    let field =
        |key: &str, value: &str| format!("<String><Key>{key}</Key><Value>{value}</Value></String>");
    format!(
        "<Entry><UUID>{}</UUID>{}{}{}{}</Entry>",
        uuid(),
        field("Title", title),
        field("UserName", user),
        field("Password", password),
        field("URL", url)
    )
}
