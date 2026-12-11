//! The picture the compositor took, and the part of it that is kept.

use std::error::Error;
use std::io::Read;

/// The largest side that is taken: far over any screen.
const LARGEST: u32 = 16_384;
/// The most pixels: two screens of 8K.
const MOST_PIXELS: u64 = 7680 * 4320 * 2;

/// Four bytes a pixel: red, green, blue and alpha.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Area {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// Whether there can be a picture of this size.
fn fits(width: u32, height: u32) -> bool {
    (1..=LARGEST).contains(&width)
        && (1..=LARGEST).contains(&height)
        && u64::from(width) * u64::from(height) <= MOST_PIXELS
}

impl Image {
    /// Reads what the compositor writes: the width and height, little end first, and the
    /// pixels.
    pub fn read(mut from: impl Read) -> Result<Self, Box<dyn Error>> {
        let mut word = [0; 4];
        let mut side = || -> Result<u32, Box<dyn Error>> {
            from.read_exact(&mut word)?;
            Ok(u32::from_le_bytes(word))
        };
        let (width, height) = (side()?, side()?);
        if !fits(width, height) {
            return Err("a picture of a size that cannot be".into());
        }
        let count = u64::from(width) * u64::from(height);
        let mut pixels = vec![0; usize::try_from(count * 4)?];
        from.read_exact(&mut pixels)?;
        Ok(Self {
            width,
            height,
            pixels,
        })
    }

    pub fn whole(&self) -> Area {
        Area {
            x: 0,
            y: 0,
            width: self.width,
            height: self.height,
        }
    }

    /// The part inside `area`, as much of it as there is. `None` if that is nothing.
    pub fn cut(&self, area: Area) -> Option<Self> {
        let width = area.width.min(self.width.checked_sub(area.x)?);
        let height = area.height.min(self.height.checked_sub(area.y)?);
        if width == 0 || height == 0 {
            return None;
        }
        let row = self.width as usize * 4;
        let pixels = self
            .pixels
            .chunks_exact(row)
            .skip(area.y as usize)
            .take(height as usize)
            .flat_map(|line| &line[area.x as usize * 4..(area.x + width) as usize * 4])
            .copied()
            .collect();
        Some(Self {
            width,
            height,
            pixels,
        })
    }

    /// As a PNG file.
    pub fn png(&self) -> Result<Vec<u8>, Box<dyn Error>> {
        let mut file = Vec::new();
        let mut encoder = png::Encoder::new(&mut file, self.width, self.height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.write_header()?.write_image_data(&self.pixels)?;
        Ok(file)
    }
}

#[cfg(test)]
mod tests;
