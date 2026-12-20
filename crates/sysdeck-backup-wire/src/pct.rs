//! A text that has to travel in a field of a line, whatever it holds: the names of a snapshot come from
//! the volume that was backed up, so they may have spaces, an `=`, a line break. Everything but
//! `A-Z a-z 0-9 . _ - + ~` (and `/`, where a path has its separators) is written `%XX` with **capital**
//! hex digits, one way to write each text: what decodes and encodes again must give the same text, so
//! that a line has one reading.

use crate::error::WireError;

const HEX: &[u8; 16] = b"0123456789ABCDEF";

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
            out.push('%');
            out.push(char::from(HEX[usize::from(byte >> 4)]));
            out.push(char::from(HEX[usize::from(byte & 15)]));
        }
    }
    out
}

fn digit(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// The text of a field, **only** if it is the canonical writing of it: capital digits, nothing
/// written `%XX` that is written plain, no `%` that is not followed by two digits, and text that
/// is UTF-8. At most `most` bytes once decoded.
pub fn decode(field: &str, slash: bool, most: usize) -> Result<String, WireError> {
    let bad = WireError::Malformed("an escaped text");
    let bytes = field.as_bytes();
    let mut out = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let byte = bytes[at];
        if byte == b'%' {
            let (high, low) = (bytes.get(at + 1).copied(), bytes.get(at + 2).copied());
            let value =
                (digit(high.ok_or(bad)?).ok_or(bad)? << 4) + digit(low.ok_or(bad)?).ok_or(bad)?;
            out.push(value);
            at += 3;
        } else {
            out.push(byte);
            at += 1;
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
