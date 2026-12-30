//! `--try-capture FILE`: takes one picture of the first screen and writes it as a PPM, to see
//! with our own eyes that the compositor drew into the buffer of the card. It is for trying
//! `sysdeck-wm` on a real machine, started by it (`SYSDECK_WM_PORTAL`); nothing asks the user.

use std::error::Error;
use std::fs::OpenOptions;
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

use sysdeck_capture::{ABGR8888, ARGB8888, XBGR8888, XRGB8888};
use wayland_client::Connection;

use sysdeck_capture::{Capturer, Picture};

pub fn run(file: &Path) -> Result<(), Box<dyn Error>> {
    let mut capturer = Capturer::connect(&Connection::connect_to_env()?)?;
    let screens = capturer.screens();
    for screen in &screens {
        println!(
            "screen {:?} {:?} at {:?}",
            screen.name, screen.size, screen.position
        );
    }
    let first = screens.first().ok_or("the compositor has no screen")?;
    let picture = capturer.grab(&first.name)?;
    let ppm = to_ppm(&picture)?;
    // Only the user reads it, and nothing is overwritten.
    let mut out = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(file)?;
    out.write_all(&ppm)?;
    println!(
        "{}x{} written to {}",
        picture.width,
        picture.height,
        file.display()
    );
    Ok(())
}

/// The picture as a binary PPM. Rows are `stride` bytes; each pixel is four.
pub fn to_ppm(picture: &Picture) -> Result<Vec<u8>, Box<dyn Error>> {
    // Where red, green and blue are among the four bytes of a pixel.
    let (red, green, blue) = match picture.format {
        XRGB8888 | ARGB8888 => (2, 1, 0),
        XBGR8888 | ABGR8888 => (0, 1, 2),
        _ => return Err("a format that cannot be written".into()),
    };
    let (width, height) = (picture.width as usize, picture.height as usize);
    let stride = picture.stride as usize;
    let mut out = format!("P6\n{width} {height}\n255\n").into_bytes();
    out.reserve(width.saturating_mul(height).saturating_mul(3));
    for row in 0..height {
        let start = row.checked_mul(stride).ok_or("a picture too big")?;
        let end = start
            .checked_add(width.checked_mul(4).ok_or("a picture too big")?)
            .ok_or("a picture too big")?;
        let pixels = picture
            .pixels
            .get(start..end)
            .ok_or("the picture is cut short")?;
        for pixel in pixels.as_chunks::<4>().0 {
            let at = |index: usize| pixel.get(index).copied().unwrap_or(0);
            out.extend_from_slice(&[at(red), at(green), at(blue)]);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests;
