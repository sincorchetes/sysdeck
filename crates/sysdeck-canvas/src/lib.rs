//! Rectangles and lines of text drawn into the pixels of a surface, shared by the programs of
//! the desktop that draw their own: the lock screen and the bar. Pixels are `ARGB8888` as
//! `wl_shm` reads them, blue first.

#![forbid(unsafe_code)]

use cosmic_text::{Attrs, Buffer, FontSystem, Metrics, Shaping, SwashCache, Wrap};

pub use cosmic_text::Color;

/// The pixels of a surface, `width` to a row.
pub struct Canvas<'a> {
    pixels: &'a mut [u8],
    width: u32,
}

impl<'a> Canvas<'a> {
    pub fn new(pixels: &'a mut [u8], width: u32) -> Self {
        Self { pixels, width }
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    /// Paints every pixel.
    pub fn fill(&mut self, color: Color) {
        let value = [color.b(), color.g(), color.r(), 0xff];
        for pixel in self.pixels.as_chunks_mut::<4>().0 {
            *pixel = value;
        }
    }

    /// Paints a rectangle; what falls outside the picture is left out.
    pub fn rectangle(&mut self, left: i32, top: i32, width: i32, height: i32, color: Color) {
        let inside = |at: i32| usize::try_from(at).unwrap_or(0);
        let (first, end) = (inside(top), inside(top.saturating_add(height)));
        let (from, to) = (inside(left), inside(left.saturating_add(width)));
        let row = (self.width as usize).saturating_mul(4).max(4);
        for line in self.pixels.chunks_exact_mut(row).take(end).skip(first) {
            let pixels = line.as_chunks_mut::<4>().0;
            for pixel in pixels.iter_mut().take(to).skip(from) {
                mix(pixel, color);
            }
        }
    }

    /// Puts one pixel over what is there; outside the picture nothing happens.
    pub fn blend(&mut self, x: i32, y: i32, color: Color) {
        let (Ok(x), Ok(y)) = (usize::try_from(x), usize::try_from(y)) else {
            return;
        };
        let width = self.width as usize;
        if x >= width {
            return;
        }
        let start = y.saturating_mul(width).saturating_add(x).saturating_mul(4);
        if let Some(pixel) = self.pixels.get_mut(start..start.saturating_add(3)) {
            mix(pixel, color);
        }
    }
}

/// Puts a color over the blue, green and red of one pixel; what was its alpha is left.
fn mix(pixel: &mut [u8], color: Color) {
    let alpha = u16::from(color.a());
    for (under, over) in pixel.iter_mut().zip([color.b(), color.g(), color.r()]) {
        let mixed = u16::from(over) * alpha + u16::from(*under) * (255 - alpha);
        *under = u8::try_from(mixed / 255).unwrap_or(u8::MAX);
    }
}

/// The fonts of the system and the letters already drawn.
pub struct Writer {
    fonts: FontSystem,
    glyphs: SwashCache,
}

/// A line of text ready to be drawn.
pub struct Line(Buffer);

impl Line {
    pub fn width(&self) -> f32 {
        self.0
            .layout_runs()
            .map(|run| run.line_w)
            .fold(0.0, f32::max)
    }
}

impl Writer {
    pub fn new() -> Self {
        Self {
            fonts: FontSystem::new(),
            glyphs: SwashCache::new(),
        }
    }

    /// Shapes `text` as one line, its height 1.4 times its `size`.
    pub fn line(&mut self, text: &str, size: f32) -> Line {
        let metrics = Metrics::new(size, size * 1.4);
        let mut buffer = Buffer::new(&mut self.fonts, metrics);
        buffer.set_wrap(Wrap::None);
        buffer.set_size(None, Some(metrics.line_height));
        buffer.set_text(text, &Attrs::new(), Shaping::Advanced, None);
        buffer.shape_until_scroll(&mut self.fonts, false);
        Line(buffer)
    }

    /// Draws a line with its top left corner there.
    pub fn draw(
        &mut self,
        canvas: &mut Canvas<'_>,
        line: &mut Line,
        left: i32,
        top: i32,
        color: Color,
    ) {
        line.0.draw(
            &mut self.fonts,
            &mut self.glyphs,
            color,
            |x, y, _, _, color| {
                canvas.blend(left.saturating_add(x), top.saturating_add(y), color);
            },
        );
    }
}

impl Default for Writer {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests;
