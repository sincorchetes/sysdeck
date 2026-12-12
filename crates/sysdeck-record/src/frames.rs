//! A picture as the video program takes it: the rows one after the other with no padding, and
//! only the part that is recorded.

use sysdeck_capture::{ABGR8888, ARGB8888, Picture, XBGR8888, XRGB8888};

/// A part of the screen, in the pixels of its picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Crop {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl Crop {
    /// Whether it is something, and all of it is inside a picture of this size.
    pub fn fits(&self, width: u32, height: u32) -> bool {
        let inside = |start: u32, length: u32, side: u32| {
            length > 0 && start.checked_add(length).is_some_and(|end| end <= side)
        };
        inside(self.x, self.width, width) && inside(self.y, self.height, height)
    }
}

/// The name `ffmpeg` gives to the bytes of each pixel of a format of the card. The names of
/// `ffmpeg` say the order of the bytes in memory, the card's the number they make: they read
/// the other way around.
pub fn pixel_format(fourcc: u32) -> Option<&'static str> {
    match fourcc {
        XRGB8888 => Some("bgr0"),
        ARGB8888 => Some("bgra"),
        XBGR8888 => Some("rgb0"),
        ABGR8888 => Some("rgba"),
        _ => None,
    }
}

/// Puts the rows of `picture` (those of `crop` if there is one), without what each is padded
/// with, in `out`, which is emptied first so that one buffer serves for every picture.
pub fn pack(picture: &Picture, crop: Option<Crop>, out: &mut Vec<u8>) -> Result<(), &'static str> {
    let whole = Crop {
        x: 0,
        y: 0,
        width: picture.width,
        height: picture.height,
    };
    let part = crop.unwrap_or(whole);
    if !part.fits(picture.width, picture.height) {
        return Err("the part to record is not inside the picture");
    }
    let number = |value: u32| usize::try_from(value).map_err(|_| "a picture too big");
    let row = number(part.width)?
        .checked_mul(4)
        .ok_or("a picture too wide")?;
    let left = number(part.x)?.checked_mul(4).ok_or("a picture too wide")?;
    let stride = number(picture.stride)?;
    if stride < number(picture.width)?.saturating_mul(4) {
        return Err("the rows are shorter than the pixels in them");
    }
    out.clear();
    for at in 0..number(part.height)? {
        let line = number(part.y)?.checked_add(at).ok_or("a picture too big")?;
        let start = line
            .checked_mul(stride)
            .and_then(|start| start.checked_add(left))
            .ok_or("a picture too big")?;
        let end = start.checked_add(row).ok_or("a picture too big")?;
        out.extend_from_slice(
            picture
                .pixels
                .get(start..end)
                .ok_or("the picture is cut short")?,
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests;
