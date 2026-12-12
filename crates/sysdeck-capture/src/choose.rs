//! What the compositor says it can draw into, and which of it to ask the card for. All of it
//! comes from outside: the lists are cut before they are read and a malformed one is nothing.

/// The most formats and modifiers kept from what the compositor lists.
pub const MOST_FORMATS: usize = 64;
pub const MOST_MODIFIERS: usize = 256;
/// The most pixels a picture may have: 16384 by 16384 is far more than any screen.
pub const MOST_PIXELS: u64 = 16_384 * 16_384;

/// `DRM_FORMAT_XRGB8888` and its siblings, as the compositor names them.
pub const XRGB8888: u32 = u32::from_le_bytes(*b"XR24");
pub const ARGB8888: u32 = u32::from_le_bytes(*b"AR24");
pub const XBGR8888: u32 = u32::from_le_bytes(*b"XB24");
pub const ABGR8888: u32 = u32::from_le_bytes(*b"AB24");
/// The ones a picture is taken in, the first liked best: with no alpha there is nothing to
/// premultiply.
const LIKED: [u32; 4] = [XRGB8888, XBGR8888, ARGB8888, ABGR8888];

/// A format with the modifiers the compositor can draw it with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offer {
    pub format: u32,
    pub modifiers: Vec<u64>,
}

/// The modifiers of one `dmabuf_format` event: an array of 64-bit numbers. A length that is
/// not a whole number of them is a broken message, and gives none.
pub fn modifiers_of(bytes: &[u8]) -> Vec<u64> {
    if !bytes.len().is_multiple_of(8) {
        return Vec::new();
    }
    let (numbers, _) = bytes.as_chunks::<8>();
    numbers
        .iter()
        .take(MOST_MODIFIERS)
        .map(|number| u64::from_ne_bytes(*number))
        .collect()
}

/// The device of a `dmabuf_device` event: a `dev_t`, 8 bytes or nothing.
pub fn device_of(bytes: &[u8]) -> Option<u64> {
    Some(u64::from_ne_bytes(bytes.try_into().ok()?))
}

/// Adds an offer, as long as there is room and the format is not there already.
pub fn keep(offers: &mut Vec<Offer>, format: u32, modifiers: Vec<u64>) {
    if modifiers.is_empty() || offers.len() >= MOST_FORMATS {
        return;
    }
    if offers.iter().all(|offer| offer.format != format) {
        offers.push(Offer { format, modifiers });
    }
}

/// The offer to take a picture in, if any is one we know how to read.
pub fn best(offers: &[Offer]) -> Option<&Offer> {
    LIKED
        .iter()
        .find_map(|liked| offers.iter().find(|offer| offer.format == *liked))
}

/// Whether a size is one to make a buffer for.
pub fn sane(width: u32, height: u32) -> bool {
    width > 0 && height > 0 && u64::from(width).saturating_mul(u64::from(height)) <= MOST_PIXELS
}

#[cfg(test)]
mod tests;
