//! A screenshot as a program asked for it: a PNG file among the pictures of the user, and its
//! address.

use std::error::Error;
use std::path::Path;

use sysdeck_capture::{ABGR8888, ARGB8888, Picture, XBGR8888, XRGB8888};

/// The picture as PNG. Rows are `stride` bytes; each pixel is four; the screen is opaque.
pub fn to_png(picture: &Picture) -> Result<Vec<u8>, Box<dyn Error>> {
    // Where red, green and blue are among the four bytes of a pixel.
    let (red, green, blue) = match picture.format {
        XRGB8888 | ARGB8888 => (2, 1, 0),
        XBGR8888 | ABGR8888 => (0, 1, 2),
        _ => return Err("a format that cannot be written".into()),
    };
    let (width, height) = (picture.width as usize, picture.height as usize);
    let stride = picture.stride as usize;
    let row_bytes = width.checked_mul(4).ok_or("a picture too big")?;
    if width == 0 || height == 0 || stride < row_bytes {
        return Err("a picture that makes no sense".into());
    }
    // What the rows need, looked at before anything is made for them.
    let needed = height
        .saturating_sub(1)
        .checked_mul(stride)
        .and_then(|before_last| before_last.checked_add(row_bytes))
        .ok_or("a picture too big")?;
    if picture.pixels.len() < needed {
        return Err("the picture is cut short".into());
    }
    let mut rgba = Vec::with_capacity(row_bytes.saturating_mul(height));
    for row in 0..height {
        let start = row.checked_mul(stride).ok_or("a picture too big")?;
        let end = start.checked_add(row_bytes).ok_or("a picture too big")?;
        let pixels = picture
            .pixels
            .get(start..end)
            .ok_or("the picture is cut short")?;
        for pixel in pixels.as_chunks::<4>().0 {
            let at = |index: usize| pixel.get(index).copied().unwrap_or(0);
            rgba.extend_from_slice(&[at(red), at(green), at(blue), 255]);
        }
    }
    let mut file = Vec::new();
    let mut encoder = png::Encoder::new(&mut file, picture.width, picture.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header()?.write_image_data(&rgba)?;
    Ok(file)
}

/// `file://` and the path, with every byte that is not plain written as `%` and its two digits.
pub fn uri_of(path: &Path) -> String {
    use std::os::unix::ffi::OsStrExt;

    let mut uri = String::from("file://");
    for &byte in path.as_os_str().as_bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~/".contains(&byte) {
            uri.push(char::from(byte));
        } else {
            uri.push_str(&format!("%{byte:02X}"));
        }
    }
    uri
}

#[cfg(test)]
mod tests;
