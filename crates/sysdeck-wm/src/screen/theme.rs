//! The pictures of the pointer, from the cursor theme of the system (`XCURSOR_THEME` and
//! `XCURSOR_SIZE`), at the pixels of the screen. Theme files are read bounded; what is not
//! there or makes no sense is simply not used. Animated cursors show their first picture.

use std::collections::HashMap;
use std::env;
use std::fs::File;
use std::io::Read;

use sysdeck_compositor::backend::allocator::Fourcc;
use sysdeck_compositor::backend::renderer::element::memory::MemoryRenderBuffer;
use sysdeck_compositor::input::pointer::CursorIcon;
use sysdeck_compositor::utils::Transform;
use xcursor::CursorTheme;
use xcursor::parser::{Image, parse_xcursor};

const MAX_BYTES: u64 = 16 * 1024 * 1024;
/// The largest side of a picture of the pointer.
const MAX_SIDE: u32 = 512;
const USUAL_SIZE: u32 = 24;
const SIZES: std::ops::RangeInclusive<u32> = 16..=96;

/// A picture of the pointer, ready to draw.
pub struct Picture {
    pub buffer: MemoryRenderBuffer,
    pub width: u32,
    pub height: u32,
    /// The pixel of the picture that points.
    pub hotspot: (u32, u32),
}

pub struct Theme {
    theme: CursorTheme,
    /// The size of the pointer with no scale.
    size: u32,
    /// By shape and size in pixels; `None` is remembered too, not to look again every frame.
    drawn: HashMap<(CursorIcon, u32), Option<Picture>>,
}

impl Theme {
    pub fn load() -> Self {
        let name = env::var("XCURSOR_THEME").unwrap_or_else(|_| "default".to_owned());
        let size = env::var("XCURSOR_SIZE").ok().and_then(|s| s.parse().ok());
        Self {
            theme: CursorTheme::load(&name),
            size: usable(size),
            drawn: HashMap::new(),
        }
    }

    /// Whether there is a theme to speak of: without one, programs keep drawing their own.
    pub fn is_there(&self) -> bool {
        self.theme.load_icon(CursorIcon::Default.name()).is_some()
    }

    /// The picture of a shape on a screen of this scale, or the usual arrow of the theme.
    pub fn picture(&mut self, shape: CursorIcon, scale: f64) -> Option<&Picture> {
        let pixels = pixels_at(self.size, scale);
        let key = (shape, pixels);
        if !self.drawn.contains_key(&key) {
            let found = self
                .read(shape, pixels)
                .or_else(|| self.read(CursorIcon::Default, pixels));
            self.drawn.insert(key, found);
        }
        self.drawn.get(&key)?.as_ref()
    }

    fn read(&self, shape: CursorIcon, pixels: u32) -> Option<Picture> {
        let names = std::iter::once(shape.name()).chain(shape.alt_names().iter().copied());
        let path = names.into_iter().find_map(|n| self.theme.load_icon(n))?;
        let mut data = Vec::new();
        let file = File::open(path).ok()?;
        file.take(MAX_BYTES).read_to_end(&mut data).ok()?;
        let images = parse_xcursor(&data)?;
        picture(nearest(&images, pixels)?)
    }
}

/// The side of the pointer in pixels of a screen of this scale.
fn pixels_at(size: u32, scale: f64) -> u32 {
    // A conversion from a float saturates.
    (f64::from(size) * scale).round() as u32
}

fn usable(asked: Option<u32>) -> u32 {
    asked.filter(|s| SIZES.contains(s)).unwrap_or(USUAL_SIZE)
}

/// The first picture of the size closest to the one wanted.
fn nearest(images: &[Image], pixels: u32) -> Option<&Image> {
    images
        .iter()
        .min_by_key(|image| image.size.abs_diff(pixels))
}

fn picture(image: &Image) -> Option<Picture> {
    let (width, height) = (image.width, image.height);
    let fits = |side: u32| (1..=MAX_SIDE).contains(&side);
    let bytes = (width as usize)
        .checked_mul(height as usize)?
        .checked_mul(4)?;
    if !fits(width) || !fits(height) || image.pixels_rgba.len() != bytes {
        return None;
    }
    let size = (i32::try_from(width).ok()?, i32::try_from(height).ok()?);
    // The bytes of the file, blue first, whatever their name in the crate.
    let buffer = MemoryRenderBuffer::from_slice(
        &image.pixels_rgba,
        Fourcc::Argb8888,
        size,
        1,
        Transform::Normal,
        None,
    );
    Some(Picture {
        buffer,
        width,
        height,
        hotspot: (image.xhot.min(width), image.yhot.min(height)),
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn image(size: u32, width: u32, height: u32, bytes: usize) -> Image {
        Image {
            size,
            width,
            height,
            xhot: 99,
            yhot: 1,
            delay: 0,
            pixels_rgba: vec![0; bytes],
            pixels_argb: Vec::new(),
        }
    }

    #[test]
    fn the_size_asked_is_taken_only_if_it_makes_sense() {
        assert_eq!(usable(None), USUAL_SIZE);
        assert_eq!(usable(Some(16)), 16);
        assert_eq!(usable(Some(96)), 96);
        assert_eq!(usable(Some(15)), USUAL_SIZE);
        assert_eq!(usable(Some(97)), USUAL_SIZE);
    }

    #[test]
    fn the_pointer_grows_with_the_scale() {
        assert_eq!(pixels_at(24, 1.0), 24);
        assert_eq!(pixels_at(24, 1.5), 36);
        assert_eq!(pixels_at(24, 2.0), 48);
    }

    #[test]
    fn the_closest_size_is_chosen() {
        let images = [image(24, 1, 1, 4), image(32, 2, 2, 16), image(48, 3, 3, 36)];
        let size = |pixels| nearest(&images, pixels).map(|i| i.size);
        assert_eq!(size(24), Some(24));
        assert_eq!(size(36), Some(32));
        assert_eq!(size(96), Some(48));
        assert_eq!(nearest(&[], 24).map(|i| i.size), None);
    }

    #[test]
    fn a_picture_that_does_not_add_up_is_not_used() {
        let good = picture(&image(24, 2, 3, 24)).unwrap();
        assert_eq!((good.width, good.height, good.hotspot), (2, 3, (2, 1)));
        for (width, height, bytes) in [
            (2, 3, 23),
            (0, 3, 0),
            (3, 0, 0),
            (MAX_SIDE + 1, 1, (MAX_SIDE as usize + 1) * 4),
        ] {
            assert!(picture(&image(24, width, height, bytes)).is_none());
        }
        let largest = MAX_SIDE as usize * 4;
        assert!(picture(&image(24, MAX_SIDE, 1, largest)).is_some());
    }
}
