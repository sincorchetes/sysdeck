//! The lines of text: shaped as on a screen with no scale, and drawn at the scale of the canvas
//! so they are sharp.

use std::{collections::HashMap, sync::Arc};

use cosmic_text::{Attrs, Buffer, Family, FontSystem, Metrics, Shaping, SwashCache, Weight, Wrap};

use crate::{Canvas, Color, HEAD, INSET, LINE};

/// The font whose emoji are in color, which the NixOS module installs.
const EMOJI: &str = "Noto Color Emoji";

/// Whether a character is an emoji, or joins or colors one.
fn is_emoji(c: char) -> bool {
    matches!(c, '\u{1f000}'..='\u{1faff}' | '\u{200d}' | '\u{fe0f}')
}

/// The text cut where it goes from emoji to the rest and back.
pub(crate) fn runs(text: &str) -> Vec<(&str, bool)> {
    let mut parts = Vec::new();
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        let emoji = is_emoji(first);
        let end = rest.find(|c| is_emoji(c) != emoji).unwrap_or(rest.len());
        let (part, after) = rest.split_at(end);
        parts.push((part, emoji));
        rest = after;
    }
    parts
}

/// Most lines kept shaped; past it the ones kept are forgotten. A text longer than
/// [`LONGEST_KEPT`] is shaped each time: what comes from outside does not fill the memory.
const MAX_KEPT: usize = 256;
const LONGEST_KEPT: usize = 512;

/// What a line was shaped from: its text, size, width, how many lines it may take and weight.
/// A line that is not wrapped has no width.
#[derive(Hash, PartialEq, Eq)]
struct Shape {
    text: String,
    size: u32,
    width: Option<u32>,
    lines: u8,
    bold: bool,
}

/// The fonts of the system and the letters already drawn.
pub struct Writer {
    fonts: FontSystem,
    glyphs: SwashCache,
    family: Family<'static>,
    kept: HashMap<Shape, Line>,
}

/// A line of text ready to be drawn. Copying it is cheap: the shape is shared.
#[derive(Clone)]
pub struct Line(Arc<Buffer>);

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
            family: Family::SansSerif,
            kept: HashMap::new(),
        }
    }

    /// Writes with the monospace font of the system, as a terminal does.
    pub fn monospace() -> Self {
        Self {
            family: Family::Monospace,
            ..Self::new()
        }
    }

    /// The name of a [`Canvas::panel`] that starts at `top`, on its top line, which is
    /// opened for it.
    pub fn title(
        &mut self,
        canvas: &mut Canvas<'_>,
        top: u32,
        text: &str,
        color: Color,
        fill: Color,
    ) {
        let room = canvas
            .width()
            .saturating_sub((INSET + 24).saturating_mul(2));
        self.title_in(canvas, (0, top, room), text, color, fill);
    }

    /// The name of a panel whose left side is `left` pixels from the edge, and whose name has
    /// `room` to be written in: `(left, top, room)`.
    pub fn title_in(
        &mut self,
        canvas: &mut Canvas<'_>,
        (panel_left, top, room): (u32, u32, u32),
        text: &str,
        color: Color,
        fill: Color,
    ) {
        let name = self.paragraph(text, 13.0, room as f32, 1, true);
        let left = panel_left.saturating_add(INSET + 12);
        let wide = name.width().ceil() as u32;
        canvas.rounded(left - 4, top.saturating_add(HEAD), wide + 8, LINE, 0, fill);
        let signed = |at: u32| i32::try_from(at).unwrap_or(i32::MAX);
        // A line of 13 points is 18 high: its middle on the line.
        self.draw(
            canvas,
            &name,
            signed(left),
            signed(top.saturating_add(1)),
            color,
        );
    }

    /// The line shaped the same way before, or the one `shape` makes, kept for the next time.
    fn kept(&mut self, key: Shape, shape: impl FnOnce(&mut Self) -> Line) -> Line {
        if key.text.len() > LONGEST_KEPT {
            return shape(self);
        }
        if let Some(line) = self.kept.get(&key) {
            return line.clone();
        }
        let line = shape(self);
        if self.kept.len() >= MAX_KEPT {
            self.kept.clear();
        }
        self.kept.insert(key, line.clone());
        line
    }

    /// Shapes `text` as one line, its height 1.4 times its `size`.
    pub fn line(&mut self, text: &str, size: f32) -> Line {
        let key = Shape {
            text: text.to_owned(),
            size: size.to_bits(),
            width: None,
            lines: 1,
            bold: false,
        };
        self.kept(key, |me| me.shape_line(text, size))
    }

    fn shape_line(&mut self, text: &str, size: f32) -> Line {
        let metrics = Metrics::new(size, size * 1.4);
        let mut buffer = Buffer::new(&mut self.fonts, metrics);
        buffer.set_wrap(Wrap::None);
        buffer.set_size(None, Some(metrics.line_height));
        let attributes = Attrs::new().family(self.family);
        buffer.set_text(text, &attributes, Shaping::Advanced, None);
        buffer.shape_until_scroll(&mut self.fonts, false);
        Line(Arc::new(buffer))
    }

    /// Shapes `text` wrapped to `width`, keeping at most `lines` of them.
    pub fn paragraph(&mut self, text: &str, size: f32, width: f32, lines: u8, bold: bool) -> Line {
        let key = Shape {
            text: text.to_owned(),
            size: size.to_bits(),
            width: Some(width.to_bits()),
            lines,
            bold,
        };
        self.kept(key, |me| {
            me.shape_paragraph(text, (size, width), lines, bold)
        })
    }

    fn shape_paragraph(
        &mut self,
        text: &str,
        (size, width): (f32, f32),
        lines: u8,
        bold: bool,
    ) -> Line {
        let metrics = Metrics::new(size, size * 1.4);
        let mut buffer = Buffer::new(&mut self.fonts, metrics);
        buffer.set_wrap(Wrap::WordOrGlyph);
        buffer.set_size(Some(width), Some(metrics.line_height * f32::from(lines)));
        let weight = if bold { Weight::BOLD } else { Weight::NORMAL };
        let attributes = Attrs::new().family(self.family).weight(weight);
        // A monospace font may have a drawing of its own for an emoji, in one color.
        let pictured = Attrs::new().family(Family::Name(EMOJI));
        let spans = runs(text).into_iter().map(|(part, emoji)| {
            let with = if emoji { &pictured } else { &attributes };
            (part, with.clone())
        });
        buffer.set_rich_text(spans, &attributes, Shaping::Advanced, None);
        buffer.shape_until_scroll(&mut self.fonts, false);
        Line(Arc::new(buffer))
    }

    /// Draws a line with its top left corner there.
    pub fn draw(
        &mut self,
        canvas: &mut Canvas<'_>,
        line: &Line,
        left: i32,
        top: i32,
        color: Color,
    ) {
        let scale = i32::try_from(canvas.scale()).unwrap_or(1);
        let (left, top) = (left.saturating_mul(scale), top.saturating_mul(scale));
        let scale = canvas.scale() as f32;
        for run in line.0.layout_runs() {
            for glyph in run.glyphs {
                let placed = glyph.physical((0.0, run.line_y * scale), scale);
                let ink = glyph.color_opt.unwrap_or(color);
                let x = left.saturating_add(placed.x);
                let y = top.saturating_add(placed.y);
                self.glyphs.with_pixels(
                    &mut self.fonts,
                    placed.cache_key,
                    ink,
                    |across, down, color| {
                        canvas.blend(x.saturating_add(across), y.saturating_add(down), color);
                    },
                );
            }
        }
    }
}

impl Default for Writer {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod kept_tests;
