//! The tooltip of an icon of the tray: a small panel in the colors of the profile, with the
//! title of the item and, under it, what it says in the muted color.

use sysdeck_canvas::{Canvas, Line, color};

use super::{Painter, SIZE};

/// What the line of the panel takes, and the room between it and the text.
const EDGE: u32 = 2;
const PAD: u32 = 7;
/// The widest the text goes before it is wrapped, and the most lines it has.
const WIDEST: f32 = 280.0;
const MOST_LINES: u8 = 4;

impl Painter {
    /// How large the panel of a tooltip is, in pixels.
    pub fn tip_size(&mut self, title: &str, text: &str) -> (u32, u32) {
        let (title, text) = self.tip_lines(title, text);
        let width = title
            .iter()
            .chain(&text)
            .map(|l| l.width().ceil() as u32)
            .max();
        let height: u32 = title.iter().chain(&text).map(Line::height).sum();
        let around = 2 * (PAD + EDGE);
        (width.unwrap_or(0) + around, height + around)
    }

    /// Fills a canvas of the size [`Self::tip_size`] said.
    pub fn tip(&mut self, canvas: &mut Canvas<'_>, size: (u32, u32), title: &str, text: &str) {
        canvas.clear();
        canvas.rounded(0, 0, size.0, size.1, 5, color(self.colors.accent));
        let inside = (
            size.0.saturating_sub(2 * EDGE),
            size.1.saturating_sub(2 * EDGE),
        );
        canvas.rounded(EDGE, EDGE, inside.0, inside.1, 3, color(self.colors.base));
        let left = i32::try_from(PAD + EDGE).unwrap_or(0);
        let mut top = left;
        let (title, text) = self.tip_lines(title, text);
        if let Some(mut line) = title {
            self.writer
                .draw(canvas, &mut line, left, top, color(self.colors.text));
            top += i32::try_from(line.height()).unwrap_or(0);
        }
        if let Some(mut lines) = text {
            self.writer
                .draw(canvas, &mut lines, left, top, color(self.colors.muted));
        }
    }

    /// The title and the text, shaped; `None` for what is empty.
    fn tip_lines(&mut self, title: &str, text: &str) -> (Option<Line>, Option<Line>) {
        let title =
            (!title.is_empty()).then(|| self.writer.paragraph(title, SIZE, WIDEST, 1, true));
        let text = (!text.is_empty())
            .then(|| self.writer.paragraph(text, SIZE, WIDEST, MOST_LINES, false));
        (title, text)
    }
}

#[cfg(test)]
mod tests;
