//! The picture of the lock screen: the box of the login screen, in the middle of the screen with
//! its name on the top line. In it, who is locked out, a mark for each character typed and one
//! line of text.

use sysdeck_canvas::{Canvas, SIDE, TOP, Writer, color};
use sysdeck_look::Colors;

/// The most marks drawn: how long a long password is stays untold.
const MARKS: usize = 32;
/// The width of the box, in pixels of the screen.
const WIDTH: u32 = 480;
const PADDING: u32 = 14;
const CURSOR: char = '▏';
const MASK: char = '•';
/// The size of the lines of the box, and of the one that says how it went.
const BIG: f32 = 16.0;
const SMALL: f32 = 13.0;

pub struct Words<'a> {
    /// What the box is called, on its top line.
    pub title: &'a str,
    /// Who is locked out, as it is to be read: `User: alice`.
    pub user: &'a str,
    /// What goes before the marks: `Password: `.
    pub label: &'a str,
    pub typed: usize,
    pub line: &'a str,
    pub wrong: bool,
}

pub struct Painter {
    writer: Writer,
    /// Those of the profile of the user.
    colors: Colors,
}

impl Painter {
    pub fn new(colors: Colors) -> Self {
        Self {
            // The font of a terminal, as the login screen and the dashboard have.
            writer: Writer::monospace(),
            colors,
        }
    }

    /// Fills a canvas `height` high.
    pub fn paint(&mut self, canvas: &mut Canvas<'_>, height: u32, words: &Words<'_>) {
        let (edge, fill) = (color(self.colors.accent), color(self.colors.base));
        canvas.fill(fill);
        let marks = MASK.to_string().repeat(words.typed.min(MARKS));
        let typed = format!("{}{marks}{CURSOR}", words.label);
        let room = WIDTH.saturating_sub(2 * (SIDE + PADDING));
        let wide = room as f32;
        let mut lines = [
            (
                self.writer.paragraph(words.user, BIG, wide, 1, false),
                false,
            ),
            (self.writer.paragraph(&typed, BIG, wide, 1, false), false),
            (
                self.writer.paragraph(words.line, SMALL, wide, 2, false),
                true,
            ),
        ];
        let gap = lines[0].0.height() / 2;
        let inside: u32 = lines.iter().map(|(line, _)| line.height()).sum::<u32>() + 2 * gap;
        let box_height = inside + TOP + SIDE + 2 * PADDING;
        let left = canvas.width().saturating_sub(WIDTH) / 2;
        let top = height.saturating_sub(box_height) / 2;
        canvas.panel_at(left, top, WIDTH, box_height, edge, fill);
        self.writer
            .title_in(canvas, (left, top, room), words.title, edge, fill);
        let x = signed(left + SIDE + PADDING);
        let mut y = top + TOP + PADDING;
        for (line, status) in &mut lines {
            let ink = if *status {
                self.status_color(words.wrong)
            } else {
                color(self.colors.text)
            };
            self.writer.draw(canvas, line, x, signed(y), ink);
            y += line.height() + gap;
        }
    }

    fn status_color(&self, wrong: bool) -> sysdeck_canvas::Color {
        color(if wrong {
            self.colors.bad
        } else {
            self.colors.muted
        })
    }
}

fn signed(at: u32) -> i32 {
    i32::try_from(at).unwrap_or(i32::MAX)
}

#[cfg(test)]
mod layout_tests;
#[cfg(test)]
mod tests;
