//! The picture of the box: lines of words, each with a role that gives it its size and its
//! color, in a panel like those of the dashboard.

use sysdeck_canvas::{Canvas, Line, SIDE, TOP, Writer, color};
use sysdeck_look::Colors;

pub const WIDTH: u32 = 480;
const PADDING: u32 = 14;
pub const TEXT_WIDTH: u32 = WIDTH - 2 * (SIDE + PADDING);

/// What a line is for, which gives it its size and color.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Title,
    What,
    Quiet,
    Wrong,
    Typed,
    Gap,
}

/// The lines shaped, so the height is known before there is anywhere to draw them. The first
/// line is the title, which goes on the top line of the panel.
pub struct Sheet(Vec<(Option<Line>, Role)>, String);

impl Sheet {
    pub fn new(writer: &mut Writer, lines: Vec<(String, Role)>) -> Self {
        let mut words = lines.into_iter();
        let title = words.next().map(|(text, _)| text).unwrap_or_default();
        let lines = words
            .map(|(text, role)| {
                let (size, most, bold) = match role {
                    Role::Title => (13.0, 1, true),
                    Role::What => (15.0, 4, true),
                    Role::Typed => (15.0, 2, false),
                    _ => (12.0, 3, false),
                };
                let width = TEXT_WIDTH as f32;
                let line =
                    (role != Role::Gap).then(|| writer.paragraph(&text, size, width, most, bold));
                (line, role)
            })
            .collect();
        Self(lines, title)
    }

    pub fn height(&self) -> u32 {
        let lines: u32 = self.0.iter().map(|(line, _)| tall(line.as_ref())).sum();
        lines + TOP + SIDE + 2 * PADDING
    }

    /// Fills `pixels`, [`WIDTH`] by [`Self::height`], with `scale` of them to each.
    pub fn draw(&mut self, writer: &mut Writer, (pixels, scale): (&mut [u8], u32), colors: Colors) {
        pixels.fill(0);
        let height = self.height();
        let mut canvas = Canvas::scaled(pixels, WIDTH, scale);
        let (edge, fill) = (color(colors.accent), color(colors.base));
        canvas.panel(0, WIDTH, height, edge, fill);
        writer.title(&mut canvas, 0, &self.1, edge, fill);
        let left = i32::try_from(SIDE + PADDING).unwrap_or(0);
        let mut top = TOP + PADDING;
        for (line, role) in &mut self.0 {
            let ink = color(match role {
                Role::Title => colors.accent,
                Role::Quiet | Role::Gap => colors.muted,
                Role::Wrong => colors.bad,
                Role::What | Role::Typed => colors.text,
            });
            let height = tall(line.as_ref());
            if let Some(line) = line {
                let at = i32::try_from(top).unwrap_or(0);
                writer.draw(&mut canvas, line, left, at, ink);
            }
            top += height;
        }
    }
}

/// A gap is half a line of the small text.
fn tall(line: Option<&Line>) -> u32 {
    line.map_or(8, Line::height)
}

#[cfg(test)]
mod tests;
