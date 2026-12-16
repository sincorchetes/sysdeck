//! WireGuard keys: a private key of its own, and the public key that goes with one.
//!
//! The curve is X25519, by `x25519-dalek` (BSD-3-Clause, no `unsafe` of ours, no network).
//! The random bytes come from the kernel (`/dev/urandom`), and the key is clamped the way
//! `wg genkey` does it. Keys are written in base64, 44 characters.

use std::{fs::File, io::Read};

use base64::{Engine, engine::general_purpose::STANDARD};
use x25519_dalek::{PublicKey, StaticSecret};

const LEN: usize = 32;

/// What a private key is made from. Never printed.
fn clamp(mut bytes: [u8; LEN]) -> [u8; LEN] {
    bytes[0] &= 248;
    bytes[31] &= 127;
    bytes[31] |= 64;
    bytes
}

/// A new private key, in base64. Fails only if the kernel cannot give random bytes.
pub fn generate() -> std::io::Result<String> {
    let mut bytes = [0_u8; LEN];
    File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    Ok(STANDARD.encode(clamp(bytes)))
}

/// The public key of a private key in base64, or `None` if that is not one.
pub fn public_of(private: &str) -> Option<String> {
    let bytes: [u8; LEN] = STANDARD.decode(private.trim()).ok()?.try_into().ok()?;
    let public = PublicKey::from(&StaticSecret::from(bytes));
    Some(STANDARD.encode(public.as_bytes()))
}

#[cfg(test)]
mod tests;
