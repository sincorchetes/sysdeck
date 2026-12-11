//! The boxes, in the shape of the password window of sysdeck: round corners, a border of the
//! accent color, a title and the text on the surface color.

use sysdeck_canvas::{Canvas, Color, Line, Writer, color};

use crate::notice::{Notice, Urgency};
use sysdeck_look::Colors as Look;

pub const WIDTH: u32 = 360;
/// Between two boxes.
const GAP: u32 = 8;
const BORDER: u32 = 2;
const PADDING: u32 = 12;
const RADIUS: u32 = 10;
const TEXT_WIDTH: u32 = WIDTH - 2 * (BORDER + PADDING);
const BAR: u32 = 8;
/// Half of it, so its ends are round.
const BAR_RADIUS: u32 = 4;

/// A box with its text shaped, so its height is known before there is anywhere to draw it.
pub struct Sheet {
    lines: Vec<(Line, Color)>,
    level: Option<u8>,
    edge: Color,
}

impl Sheet {
    pub fn new(writer: &mut Writer, look: Look, notice: &Notice) -> Self {
        let urgent = notice.urgency == Urgency::Critical;
        let edge = color(if urgent { look.bad } else { look.accent });
        let width = TEXT_WIDTH as f32;
        let parts = [
            (&notice.app, 11.0, 1, false, edge),
            (&notice.summary, 14.0, 2, true, color(look.text)),
            (&notice.body, 13.0, 4, false, color(look.text)),
        ];
        let lines = parts
            .into_iter()
            .filter(|(text, ..)| !text.is_empty())
            .map(|(text, size, most, bold, color)| {
                (writer.paragraph(text, size, width, most, bold), color)
            })
            .collect();
        Self {
            lines,
            level: notice.level,
            edge,
        }
    }

    pub fn height(&self) -> u32 {
        let text: u32 = self.lines.iter().map(|(line, _)| line.height()).sum();
        let bar = self.level.map_or(0, |_| BAR + GAP);
        text + bar + 2 * (BORDER + PADDING)
    }

    fn draw(&mut self, writer: &mut Writer, canvas: &mut Canvas<'_>, look: Look, top: u32) {
        let height = self.height();
        canvas.rounded(0, top, WIDTH, height, RADIUS, self.edge);
        let inner = (WIDTH - 2 * BORDER, height - 2 * BORDER);
        canvas.rounded(
            BORDER,
            top + BORDER,
            inner.0,
            inner.1,
            RADIUS - BORDER,
            color(look.surface),
        );
        let left = BORDER + PADDING;
        let mut y = top + BORDER + PADDING;
        for (line, color) in &mut self.lines {
            writer.draw(canvas, line, signed(left), signed(y), *color);
            y += line.height();
        }
        if let Some(level) = self.level {
            let full = TEXT_WIDTH * u32::from(level.min(100)) / 100;
            canvas.rounded(
                left,
                y + GAP,
                TEXT_WIDTH,
                BAR,
                BAR_RADIUS,
                color(look.muted),
            );
            canvas.rounded(left, y + GAP, full, BAR, BAR_RADIUS, color(look.accent));
        }
    }
}

fn signed(at: u32) -> i32 {
    i32::try_from(at).unwrap_or(i32::MAX)
}

/// How tall the surface of these boxes is.
pub fn height(sheets: &[Sheet]) -> u32 {
    let boxes: u32 = sheets.iter().map(Sheet::height).sum();
    let between = u32::try_from(sheets.len().saturating_sub(1)).unwrap_or(0);
    boxes + between * GAP
}

/// Draws the boxes one under another on a canvas [`WIDTH`] wide, and says where each one is.
pub fn draw(
    writer: &mut Writer,
    pixels: &mut [u8],
    look: Look,
    sheets: &mut [Sheet],
) -> Vec<(u32, u32)> {
    pixels.fill(0);
    let mut canvas = Canvas::new(pixels, WIDTH);
    let mut top = 0;
    let mut spans = Vec::new();
    for sheet in sheets {
        sheet.draw(writer, &mut canvas, look, top);
        let bottom = top + sheet.height();
        spans.push((top, bottom));
        top = bottom + GAP;
    }
    spans
}

/// Which box is at `y`.
pub fn at(spans: &[(u32, u32)], y: f64) -> Option<usize> {
    spans
        .iter()
        .position(|(top, bottom)| y >= f64::from(*top) && y < f64::from(*bottom))
}

#[cfg(test)]
mod tests;
