//! A text that has to travel in a field of a line, whatever it holds: the names of a snapshot come from
//! the volume that was backed up, so they may have spaces, an `=`, a line break. Everything but
//! `A-Z a-z 0-9 . _ - + ~` (and `/`, where a path has its separators) is written `%XX` with **capital**
//! hex digits, one way to write each text: what decodes and encodes again must give the same text, so
//! that a line has one reading.

use std::fmt::Write;

use crate::error::WireError;

fn plain(byte: u8, slash: bool) -> bool {
    byte.is_ascii_alphanumeric() || b"._-+~".contains(&byte) || (slash && byte == b'/')
}

/// `text` as it goes in a field. `slash` keeps `/` as it is, for a path.
pub fn encode(text: &str, slash: bool) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if plain(byte, slash) {
            out.push(char::from(byte));
        } else {
            // Writing to a `String` does not fail.
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

fn digit(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' | b'A'..=b'F' => u8::try_from(char::from(byte).to_digit(16)?).ok(),
        _ => None,
    }
}

/// The byte that two capital hex digits write.
fn escaped(high: u8, low: u8) -> Option<u8> {
    digit(high)?.checked_mul(16)?.checked_add(digit(low)?)
}

/// The text of a field, **only** if it is the canonical writing of it: capital digits, nothing
/// written `%XX` that is written plain, no `%` that is not followed by two digits, and text that
/// is UTF-8. At most `most` bytes once decoded.
pub fn decode(field: &str, slash: bool, most: usize) -> Result<String, WireError> {
    let bad = WireError::Malformed("an escaped text");
    let mut out = Vec::new();
    let mut rest = field.as_bytes();
    while let Some((byte, after)) = rest.split_first() {
        if *byte == b'%' {
            let ([high, low], tail) = after.split_first_chunk::<2>().ok_or(bad)?;
            out.push(escaped(*high, *low).ok_or(bad)?);
            rest = tail;
        } else {
            out.push(*byte);
            rest = after;
        }
        if out.len() > most {
            return Err(WireError::TooLong);
        }
    }
    let text = String::from_utf8(out).map_err(|_| bad)?;
    if encode(&text, slash) == field {
        Ok(text)
    } else {
        Err(bad)
    }
}
