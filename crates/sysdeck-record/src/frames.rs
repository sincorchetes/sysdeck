//! A picture as the video program takes it: the rows one after the other with no padding.

use sysdeck_capture::{ABGR8888, ARGB8888, Picture, XBGR8888, XRGB8888};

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

/// Puts the rows of `picture`, without what each is padded with, in `out`, which is emptied
/// first so that one buffer serves for every picture.
pub fn pack(picture: &Picture, out: &mut Vec<u8>) -> Result<(), &'static str> {
    let row = usize::try_from(picture.width)
        .ok()
        .and_then(|width| width.checked_mul(4))
        .ok_or("a picture too wide")?;
    let stride = usize::try_from(picture.stride).map_err(|_| "a stride too big")?;
    let rows = usize::try_from(picture.height).map_err(|_| "a picture too tall")?;
    if stride < row {
        return Err("the rows are shorter than the pixels in them");
    }
    out.clear();
    for at in 0..rows {
        let start = at.checked_mul(stride).ok_or("a picture too big")?;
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
mod tests {
    use super::*;

    fn picture(width: u32, height: u32, stride: u32, pixels: Vec<u8>) -> Picture {
        Picture {
            width,
            height,
            format: XRGB8888,
            stride,
            pixels,
        }
    }

    #[test]
    fn the_names_are_the_bytes_the_other_way_around() {
        assert_eq!(pixel_format(XRGB8888), Some("bgr0"));
        assert_eq!(pixel_format(ARGB8888), Some("bgra"));
        assert_eq!(pixel_format(XBGR8888), Some("rgb0"));
        assert_eq!(pixel_format(ABGR8888), Some("rgba"));
        assert_eq!(pixel_format(0x1234), None);
    }

    #[test]
    fn rows_with_no_padding_are_kept_whole() {
        let pixels: Vec<u8> = (0..16).collect();
        let mut out = vec![99];
        pack(&picture(2, 2, 8, pixels.clone()), &mut out).unwrap();
        assert_eq!(out, pixels);
    }

    #[test]
    fn the_padding_at_the_end_of_each_row_is_left_out() {
        // Two pixels of eight bytes in rows of twelve.
        let mut pixels = vec![0u8; 24];
        pixels[..8].copy_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8]);
        pixels[12..20].copy_from_slice(&[9, 10, 11, 12, 13, 14, 15, 16]);
        let mut out = Vec::new();
        pack(&picture(2, 2, 12, pixels), &mut out).unwrap();
        assert_eq!(out, (1..=16).collect::<Vec<u8>>());
    }

    #[test]
    fn the_last_row_needs_no_padding() {
        let mut out = Vec::new();
        // Rows of twelve bytes for eight of pixels, and the last row is not padded.
        pack(&picture(2, 2, 12, vec![7; 20]), &mut out).unwrap();
        assert_eq!(out.len(), 16);
    }

    #[test]
    fn a_picture_that_is_cut_short_or_has_rows_that_do_not_fit_is_an_error() {
        let mut out = Vec::new();
        assert!(pack(&picture(2, 2, 8, vec![0; 15]), &mut out).is_err());
        assert!(pack(&picture(4, 1, 8, vec![0; 16]), &mut out).is_err());
        assert!(pack(&picture(2, 2, u32::MAX, vec![0; 16]), &mut out).is_err());
        assert!(pack(&picture(u32::MAX, 2, u32::MAX, vec![0; 16]), &mut out).is_err());
    }
}
