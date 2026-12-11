//! Rectangles and lines of text drawn into the pixels of a surface, shared by the programs of
//! the desktop that draw their own: the lock screen and the bar. Pixels are `ARGB8888` as
//! `wl_shm` reads them, blue first.

#![forbid(unsafe_code)]

use cosmic_text::{Attrs, Buffer, FontSystem, Metrics, Shaping, SwashCache, Weight, Wrap};

pub use cosmic_text::Color;

/// The border of a [`Canvas::framed`] box and the radius of its corners.
pub const BORDER: u32 = 2;
const RADIUS: u32 = 10;

/// A color of the profile, opaque.
pub fn color(sysdeck_look::Rgb(red, green, blue): sysdeck_look::Rgb) -> Color {
    Color::rgb(red, green, blue)
}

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

    /// A rectangle with round corners, opaque where it is: for a surface that is transparent
    /// around it.
    pub fn rounded(
        &mut self,
        left: u32,
        top: u32,
        width: u32,
        height: u32,
        radius: u32,
        color: Color,
    ) {
        let radius = radius.min(width / 2).min(height / 2);
        let value = [color.b(), color.g(), color.r(), 0xff];
        let stride = (self.width as usize).saturating_mul(4).max(4);
        let rows = self.pixels.chunks_exact_mut(stride);
        let rows = rows.skip(top as usize).take(height as usize);
        for (row, y) in rows.zip(0..) {
            // How far this row is cut in from each side by the curve of its corner.
            let from_edge = u32::min(y, height - 1 - y);
            let cut = inset(radius, from_edge);
            let pixels = row.as_chunks_mut::<4>().0.iter_mut();
            let inside = pixels
                .skip(left.saturating_add(cut) as usize)
                .take(width.saturating_sub(cut.saturating_mul(2)) as usize);
            inside.for_each(|pixel| *pixel = value);
        }
    }

    /// The box of the desktop, as the password window of the dashboard is: round corners, a
    /// border of `edge` and `fill` inside.
    pub fn framed(&mut self, top: u32, width: u32, height: u32, edge: Color, fill: Color) {
        self.rounded(0, top, width, height, RADIUS, edge);
        self.rounded(
            BORDER,
            top.saturating_add(BORDER),
            width.saturating_sub(BORDER.saturating_mul(2)),
            height.saturating_sub(BORDER.saturating_mul(2)),
            RADIUS - BORDER,
            fill,
        );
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

/// The cut of a round corner of `radius` on the row `from_edge` rows into it.
fn inset(radius: u32, from_edge: u32) -> u32 {
    if from_edge >= radius {
        return 0;
    }
    // Pythagoras from the center of the curve, at the middle of the row.
    let up = f64::from(radius - from_edge) - 0.5;
    let across = (f64::from(radius).powi(2) - up.powi(2)).max(0.0).sqrt();
    radius.saturating_sub(across.round() as u32)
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
    /// How tall what was shaped is, all its lines.
    pub fn height(&self) -> u32 {
        let height = self.0.layout_runs().count() as f32 * self.0.metrics().line_height;
        height.ceil() as u32
    }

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

    /// Shapes `text` wrapped to `width`, keeping at most `lines` of them.
    pub fn paragraph(&mut self, text: &str, size: f32, width: f32, lines: u8, bold: bool) -> Line {
        let metrics = Metrics::new(size, size * 1.4);
        let mut buffer = Buffer::new(&mut self.fonts, metrics);
        buffer.set_wrap(Wrap::WordOrGlyph);
        buffer.set_size(Some(width), Some(metrics.line_height * f32::from(lines)));
        let weight = if bold { Weight::BOLD } else { Weight::NORMAL };
        let attributes = Attrs::new().weight(weight);
        buffer.set_text(text, &attributes, Shaping::Advanced, None);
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
