// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! What a session of capture says of the pictures it can give, in values already bounded.

/// The most modifiers that are kept of one format.
pub const MOST_MODIFIERS: usize = 256;

/// The most formats that are kept of a session.
pub const MOST_FORMATS: usize = 64;

/// A format of buffer of the card that a picture can be given in, and how it may be laid out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Format {
    /// A `DRM_FORMAT_*` code.
    pub code: u32,
    pub modifiers: Vec<u64>,
}

/// What a session can give. It is told once all of it is known (`done`), and again if it changes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Constraints {
    /// The size of the picture, in pixels.
    pub size: (u32, u32),
    /// The card that makes the buffers, if the compositor said (`dev_t`).
    pub device: Option<u64>,
    pub formats: Vec<Format>,
}

/// The modifiers of an array of the protocol (numbers of eight bytes), at most `MOST_MODIFIERS`; an
/// array that is not whole numbers is none.
pub(super) fn modifiers_of(bytes: &[u8]) -> Vec<u64> {
    let (numbers, rest) = bytes.as_chunks::<8>();
    if !rest.is_empty() {
        return Vec::new();
    }
    numbers
        .iter()
        .take(MOST_MODIFIERS)
        .map(|number| u64::from_ne_bytes(*number))
        .collect()
}

/// The card of an array of the protocol: eight bytes or nothing.
pub(super) fn device_of(bytes: &[u8]) -> Option<u64> {
    Some(u64::from_ne_bytes(bytes.try_into().ok()?))
}

#[cfg(test)]
mod tests;
