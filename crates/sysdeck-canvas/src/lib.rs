//! Rectangles and lines of text drawn into the pixels of a surface, shared by the programs of
//! the desktop that draw their own: the lock screen and the bar. Pixels are `ARGB8888` as
//! `wl_shm` reads them, blue first.

#![forbid(unsafe_code)]

mod image;
mod text;

pub use cosmic_text::Color;
pub use text::{Line, Writer};

/// How far the line of a [`Canvas::panel`] is from its edges, and how thick it is.
const INSET: u32 = 6;
const LINE: u32 = 2;
/// Where the top line is: lower than the others, for the title that sits on it.
const HEAD: u32 = 9;
/// The corners of a panel are all but square, as those the dashboard draws.
const RADIUS: u32 = 5;
/// The corner inside the line, which follows the outer one.
const INNER_RADIUS: u32 = 3;
/// What a panel takes from each side and the bottom, and from the top, before its content.
pub const SIDE: u32 = INSET + LINE;
pub const TOP: u32 = HEAD + LINE;

/// A color of the profile, opaque.
pub fn color(sysdeck_look::Rgb(red, green, blue): sysdeck_look::Rgb) -> Color {
    Color::rgb(red, green, blue)
}

/// The most pixels of the surface to one of the screen: what the compositor says is bounded.
const MAX_SCALE: u32 = 4;

/// A scale a surface can be drawn at, from the one the compositor said.
pub fn scale_of(said: i32) -> u32 {
    u32::try_from(said).unwrap_or(1).clamp(1, MAX_SCALE)
}

/// The pixels of a surface. Everything is placed and measured in the pixels of the screen, as
/// with no scale; on a screen with one, there are `scale` pixels of the surface to each, so
/// the picture is `width * scale` pixels to a row.
pub struct Canvas<'a> {
    pixels: &'a mut [u8],
    width: u32,
    scale: u32,
}

impl<'a> Canvas<'a> {
    pub fn new(pixels: &'a mut [u8], width: u32) -> Self {
        Self::scaled(pixels, width, 1)
    }

    pub fn scaled(pixels: &'a mut [u8], width: u32, scale: u32) -> Self {
        let scale = scale.clamp(1, MAX_SCALE);
        Self {
            pixels,
            width,
            scale,
        }
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    fn scale(&self) -> u32 {
        self.scale
    }

    /// The pixels of a row of the surface.
    fn row(&self) -> usize {
        (self.width as usize).saturating_mul(self.scale as usize)
    }

    fn stride(&self) -> usize {
        self.row().saturating_mul(4).max(4)
    }

    /// Paints every pixel.
    pub fn fill(&mut self, color: Color) {
        let value = [color.b(), color.g(), color.r(), 0xff];
        for pixel in self.pixels.as_chunks_mut::<4>().0 {
            *pixel = value;
        }
    }

    /// Makes every pixel clear: for a surface of which only some parts are drawn.
    pub fn clear(&mut self) {
        self.pixels.fill(0);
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
        let [left, top, width, height, radius] =
            [left, top, width, height, radius].map(|n| n.saturating_mul(self.scale));
        let radius = radius.min(width / 2).min(height / 2);
        let value = [color.b(), color.g(), color.r(), 0xff];
        let stride = self.stride();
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

    /// A panel as the dashboard draws them: a square of `fill` with a thin `line` around, on
    /// whose top [`Writer::title`] puts the name.
    pub fn panel(&mut self, top: u32, width: u32, height: u32, line: Color, fill: Color) {
        self.panel_at(0, top, width, height, line, fill);
    }

    /// The same panel with its left side `left` pixels from the edge: a box in the middle of a
    /// surface that is larger.
    pub fn panel_at(
        &mut self,
        left: u32,
        top: u32,
        width: u32,
        height: u32,
        line: Color,
        fill: Color,
    ) {
        self.rounded(left, top, width, height, 0, fill);
        let inner = width.saturating_sub(INSET.saturating_mul(2));
        let tall = height.saturating_sub(HEAD.saturating_add(INSET));
        let from = top.saturating_add(HEAD);
        self.rounded(left.saturating_add(INSET), from, inner, tall, RADIUS, line);
        self.rounded(
            left.saturating_add(INSET + LINE),
            from.saturating_add(LINE),
            inner.saturating_sub(LINE.saturating_mul(2)),
            tall.saturating_sub(LINE.saturating_mul(2)),
            INNER_RADIUS,
            fill,
        );
    }

    /// Paints a rectangle; what falls outside the picture is left out.
    pub fn rectangle(&mut self, left: i32, top: i32, width: i32, height: i32, color: Color) {
        let scale = self.scale as usize;
        let inside = |at: i32| usize::try_from(at).unwrap_or(0).saturating_mul(scale);
        let (first, end) = (inside(top), inside(top.saturating_add(height)));
        let (from, to) = (inside(left), inside(left.saturating_add(width)));
        let row = self.stride();
        for line in self.pixels.chunks_exact_mut(row).take(end).skip(first) {
            let pixels = line.as_chunks_mut::<4>().0;
            for pixel in pixels.iter_mut().take(to).skip(from) {
                mix(pixel, color);
            }
        }
    }

    /// Puts one pixel of the surface over what is there; outside the picture nothing happens.
    fn blend(&mut self, x: i32, y: i32, color: Color) {
        let (Ok(x), Ok(y)) = (usize::try_from(x), usize::try_from(y)) else {
            return;
        };
        let width = self.row();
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
    match color.a() {
        0 => return,
        u8::MAX => {
            pixel[..3].copy_from_slice(&[color.b(), color.g(), color.r()]);
            return;
        }
        _ => {}
    }
    let alpha = u16::from(color.a());
    for (under, over) in pixel.iter_mut().zip([color.b(), color.g(), color.r()]) {
        let mixed = u16::from(over) * alpha + u16::from(*under) * (255 - alpha);
        *under = u8::try_from(mixed / 255).unwrap_or(u8::MAX);
    }
}

#[cfg(test)]
mod offset_tests;
#[cfg(test)]
mod tests;
