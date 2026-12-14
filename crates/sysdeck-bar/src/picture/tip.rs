//! The tooltip of an icon of the tray: a small panel in the colors of the profile, with the
//! picture the app says, its title and, under it, what it says in the muted color.

use sysdeck_canvas::{Canvas, Line, color};
use sysdeck_tray::Image;

use super::{Painter, SIZE};

/// What the line of the panel takes, and the room between it and the text.
const EDGE: u32 = 2;
const PAD: u32 = 7;
/// The widest the text goes before it is wrapped, and the most lines it has.
const WIDEST: f32 = 280.0;
const MOST_LINES: u8 = 4;
/// The side of the picture of a tooltip, and what is left between it and the words.
const PICTURE: u32 = 24;
const BESIDE: u32 = 8;

/// What a tooltip says: a picture, a title and a text, each of which may be missing.
#[derive(Clone, Copy, Default)]
pub struct Tip<'a> {
    pub picture: Option<&'a Image>,
    pub title: &'a str,
    pub text: &'a str,
}

impl Painter {
    /// How large the panel of a tooltip is, in pixels.
    pub fn tip_size(&mut self, tip: Tip<'_>) -> (u32, u32) {
        let (title, text) = self.tip_lines(tip);
        let words = title.iter().chain(&text);
        let wide = words
            .clone()
            .map(|l| l.width().ceil() as u32)
            .max()
            .unwrap_or(0);
        let high: u32 = words.map(Line::height).sum();
        let gap = if wide > 0 { BESIDE } else { 0 };
        let beside = if tip.picture.is_some() {
            PICTURE + gap
        } else {
            0
        };
        let tall = if tip.picture.is_some() {
            high.max(PICTURE)
        } else {
            high
        };
        let around = 2 * (PAD + EDGE);
        (beside + wide + around, tall + around)
    }

    /// Fills a canvas of the size [`Self::tip_size`] said.
    pub fn tip(&mut self, canvas: &mut Canvas<'_>, size: (u32, u32), tip: Tip<'_>) {
        canvas.clear();
        canvas.rounded(0, 0, size.0, size.1, 5, color(self.colors.accent));
        let inside = (
            size.0.saturating_sub(2 * EDGE),
            size.1.saturating_sub(2 * EDGE),
        );
        canvas.rounded(EDGE, EDGE, inside.0, inside.1, 3, color(self.colors.base));
        let left = i32::try_from(PAD + EDGE).unwrap_or(0);
        let top = left;
        let mut words = left;
        if let Some(picture) = tip.picture {
            let source = (picture.width, picture.height);
            canvas.image(left, top, PICTURE, source, &picture.pixels);
            words += i32::try_from(PICTURE + BESIDE).unwrap_or(0);
        }
        let (title, text) = self.tip_lines(tip);
        let high: u32 = title.iter().chain(&text).map(Line::height).sum();
        // The words are centered on a picture that is taller than them.
        let mut at = top
            + i32::try_from(PICTURE.saturating_sub(high) / 2).unwrap_or(0)
                * i32::from(tip.picture.is_some());
        if let Some(mut line) = title {
            self.writer
                .draw(canvas, &mut line, words, at, color(self.colors.text));
            at += i32::try_from(line.height()).unwrap_or(0);
        }
        if let Some(mut lines) = text {
            self.writer
                .draw(canvas, &mut lines, words, at, color(self.colors.muted));
        }
    }

    /// The title and the text, shaped; `None` for what is empty.
    fn tip_lines(&mut self, tip: Tip<'_>) -> (Option<Line>, Option<Line>) {
        let (title, text) = (tip.title, tip.text);
        let title =
            (!title.is_empty()).then(|| self.writer.paragraph(title, SIZE, WIDEST, 1, true));
        let text = (!text.is_empty())
            .then(|| self.writer.paragraph(text, SIZE, WIDEST, MOST_LINES, false));
        (title, text)
    }
}

#[cfg(test)]
mod tests;
