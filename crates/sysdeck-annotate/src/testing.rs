//! What the tests of the shapes share.

use crate::model::Rgb;
use crate::surface::Surface;

pub const RED: Rgb = [255, 0, 0];

pub fn blank(width: u32, height: u32) -> Vec<u8> {
    vec![0; (width * height * 4) as usize]
}

/// Which places are red, as rows of `#` and `.`.
pub fn drawn(pixels: &mut [u8], width: u32, height: u32) -> Vec<String> {
    let surface = Surface::new(pixels, width, height).unwrap();
    (0..height as i32)
        .map(|y| {
            (0..width as i32)
                .map(|x| match surface.pixel(x, y) {
                    Some([0, 0, 255, 255]) => '#',
                    _ => '.',
                })
                .collect()
        })
        .collect()
}
