//! Turning what was read into an entry of the history, if it is one: a text must be valid UTF-8
//! and an image must be what its type says as far as its first bytes tell. Anything else is
//! dropped and is not an error: it was only something that a program copied.

use zeroize::Zeroizing;

use crate::{choose::Pick, history::Content};

const PNG: [u8; 8] = *b"\x89PNG\r\n\x1a\n";
const JPEG: [u8; 3] = [0xff, 0xd8, 0xff];

/// The entry that `bytes` make of what `pick` asked for.
pub fn content_of(pick: &Pick, mut bytes: Zeroizing<Vec<u8>>) -> Option<Content> {
    if bytes.is_empty() {
        return None;
    }
    if !pick.image {
        // The buffer moves into the text, with no copy; one that is not text is wiped.
        return match String::from_utf8(std::mem::take(&mut *bytes)) {
            Ok(text) => Some(Content::Text(Zeroizing::new(text))),
            Err(error) => {
                drop(Zeroizing::new(error.into_bytes()));
                None
            }
        };
    }
    let looks_right = match pick.mime.as_str() {
        "image/png" => bytes.starts_with(&PNG),
        "image/jpeg" => bytes.starts_with(&JPEG),
        "image/webp" => bytes.len() > 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP",
        _ => false,
    };
    looks_right.then(|| Content::Image {
        mime: pick.mime.clone(),
        bytes,
    })
}

#[cfg(test)]
mod tests;
