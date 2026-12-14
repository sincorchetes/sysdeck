//! The picture of an icon, as `wl_shm` reads it: `ARGB8888` with the color already
//! multiplied by the alpha, blue first. Everything an app gives is bounded before it is kept.

use std::fs::File;
use std::io::BufReader;
use std::path::Path;

/// The widest or tallest icon kept: larger ones are left out, not shrunk.
pub const SIDE: u32 = 256;
/// The most bytes of a file read to find an icon.
const MOST_FILE: u64 = 1 << 20;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    /// Four bytes to a pixel, `width * height` of them.
    pub pixels: Vec<u8>,
}

impl Image {
    /// From what `IconPixmap` carries: `ARGB32` in network order, not multiplied.
    pub fn from_pixmap(width: i32, height: i32, data: &[u8]) -> Option<Self> {
        let (width, height) = (u32::try_from(width).ok()?, u32::try_from(height).ok()?);
        if !sized(width, height) || data.len() != pixel_bytes(width, height)? {
            return None;
        }
        let pixels = data
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|&[a, r, g, b]| premultiplied(r, g, b, a))
            .collect();
        Some(Self {
            width,
            height,
            pixels,
        })
    }

    /// From a PNG file, if it is not too large in bytes or in pixels.
    pub fn from_png(path: &Path) -> Option<Self> {
        let file = File::open(path).ok()?;
        if !file.metadata().ok()?.is_file() || file.metadata().ok()?.len() > MOST_FILE {
            return None;
        }
        Self::from_reader(BufReader::new(file))
    }

    /// From the bytes of a PNG, if there are not too many of them.
    pub fn from_png_bytes(bytes: &[u8]) -> Option<Self> {
        if bytes.len() as u64 > MOST_FILE {
            return None;
        }
        Self::from_reader(std::io::Cursor::new(bytes))
    }

    fn from_reader(source: impl std::io::BufRead + std::io::Seek) -> Option<Self> {
        let mut decoder = png::Decoder::new(source);
        decoder.set_transformations(png::Transformations::normalize_to_color8());
        let mut reader = decoder.read_info().ok()?;
        let (width, height) = (reader.info().width, reader.info().height);
        if !sized(width, height) {
            return None;
        }
        let mut data = vec![0; reader.output_buffer_size()?];
        let frame = reader.next_frame(&mut data).ok()?;
        let channels = match frame.color_type {
            png::ColorType::Grayscale => 1,
            png::ColorType::GrayscaleAlpha => 2,
            png::ColorType::Rgb => 3,
            png::ColorType::Rgba => 4,
            png::ColorType::Indexed => return None,
        };
        let pixels = data
            .get(..frame.buffer_size())?
            .chunks_exact(channels)
            .flat_map(|p| match *p {
                [v] => premultiplied(v, v, v, 255),
                [v, a] => premultiplied(v, v, v, a),
                [r, g, b] => premultiplied(r, g, b, 255),
                [r, g, b, a] => premultiplied(r, g, b, a),
                _ => [0; 4],
            })
            .collect();
        Some(Self {
            width,
            height,
            pixels,
        })
    }
}

fn sized(width: u32, height: u32) -> bool {
    (1..=SIDE).contains(&width) && (1..=SIDE).contains(&height)
}

fn pixel_bytes(width: u32, height: u32) -> Option<usize> {
    usize::try_from(width.checked_mul(height)?.checked_mul(4)?).ok()
}

/// One pixel as `wl_shm` reads it.
fn premultiplied(r: u8, g: u8, b: u8, a: u8) -> [u8; 4] {
    let by = |c: u8| u8::try_from(u16::from(c) * u16::from(a) / 255).unwrap_or(u8::MAX);
    [by(b), by(g), by(r), a]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pixmap_is_turned_into_pixels_as_the_screen_reads_them() {
        let image = Image::from_pixmap(1, 1, &[128, 255, 0, 100]).unwrap();
        assert_eq!(image.pixels, [50, 0, 128, 128]);
    }

    #[test]
    fn a_pixmap_with_the_wrong_length_or_size_is_refused() {
        assert_eq!(Image::from_pixmap(2, 2, &[0; 4]), None);
        assert_eq!(Image::from_pixmap(0, 1, &[]), None);
        assert_eq!(Image::from_pixmap(-1, 1, &[0; 4]), None);
        assert_eq!(Image::from_pixmap(100_000, 100_000, &[]), None);
    }

    fn written(
        name: &str,
        width: u32,
        height: u32,
        color: png::ColorType,
        data: &[u8],
    ) -> std::path::PathBuf {
        let path =
            std::env::temp_dir().join(format!("sysdeck-tray-{}-{name}.png", std::process::id()));
        let mut encoder = png::Encoder::new(File::create(&path).unwrap(), width, height);
        encoder.set_color(color);
        encoder.set_depth(png::BitDepth::Eight);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(data)
            .unwrap();
        path
    }

    #[test]
    fn a_png_is_read_and_removed_after() {
        let path = written("rgba", 1, 1, png::ColorType::Rgba, &[255, 0, 0, 255]);
        let image = Image::from_png(&path);
        std::fs::remove_file(&path).unwrap();
        assert_eq!(image.unwrap().pixels, [0, 0, 255, 255]);
    }

    #[test]
    fn a_png_without_alpha_is_opaque() {
        let path = written("rgb", 1, 1, png::ColorType::Rgb, &[0, 255, 0]);
        let image = Image::from_png(&path);
        std::fs::remove_file(&path).unwrap();
        assert_eq!(image.unwrap().pixels, [0, 255, 0, 255]);
    }

    #[test]
    fn a_png_is_read_from_bytes_too_if_they_are_not_too_many() {
        let path = written("bytes", 1, 1, png::ColorType::Rgba, &[0, 0, 255, 255]);
        let bytes = std::fs::read(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(
            Image::from_png_bytes(&bytes).unwrap().pixels,
            [255, 0, 0, 255]
        );
        assert_eq!(
            Image::from_png_bytes(&vec![0; (MOST_FILE + 1) as usize]),
            None
        );
        assert_eq!(Image::from_png_bytes(b"nope"), None);
    }

    #[test]
    fn what_is_not_a_png_is_refused() {
        let path =
            std::env::temp_dir().join(format!("sysdeck-tray-{}-text.png", std::process::id()));
        std::fs::write(&path, b"not a png").unwrap();
        let image = Image::from_png(&path);
        std::fs::remove_file(&path).unwrap();
        assert_eq!(image, None);
        assert_eq!(Image::from_png(Path::new("/nonexistent/icon.png")), None);
    }
}
