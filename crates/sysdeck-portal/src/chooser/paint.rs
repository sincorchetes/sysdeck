//! The picture of the window: a panel like the one of the password window, with the screens
//! to choose from. What comes from outside (the name of the program and of the screens) has
//! no control characters and an end.

use rust_i18n::t;
use sysdeck_canvas::{Canvas, Line, SIDE, TOP, Writer, color};
use sysdeck_look::Colors;

use super::choice::Choice;

pub const WIDTH: u32 = 480;
const PADDING: u32 = 14;
const TEXT_WIDTH: u32 = WIDTH - 2 * (SIDE + PADDING);
const LONGEST: usize = 80;
const MARK: char = '●';
const NO_MARK: char = '○';

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Title,
    What,
    Quiet,
    Chosen,
    Gap,
}

/// What comes from outside has no control characters and an end.
pub fn clean(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .take(LONGEST)
        .collect()
}

/// The lines of the window, from the top. `app` is what the program calls itself, which may be
/// nothing, and cannot be trusted: the user decides by what they see on the list.
pub fn words(app: &str, choice: &Choice) -> Vec<(String, Role)> {
    let app = match clean(app).trim() {
        "" => t!("portal.unknown_app").into_owned(),
        name => name.to_owned(),
    };
    let mut lines = vec![
        (t!("portal.title").into_owned(), Role::Title),
        (t!("portal.asks", app = app).into_owned(), Role::What),
        (String::new(), Role::Gap),
    ];
    for (index, screen) in choice.screens().iter().enumerate() {
        let chosen = index == choice.selected();
        let (wide, high) = screen.size;
        let line = format!(
            "{} {}  {}  {wide}x{high}",
            if chosen { MARK } else { NO_MARK },
            index.saturating_add(1),
            clean(&screen.name),
        );
        lines.push((line, if chosen { Role::Chosen } else { Role::Quiet }));
    }
    lines.push((String::new(), Role::Gap));
    lines.push((t!("portal.help").into_owned(), Role::Quiet));
    lines
}

/// The lines shaped, so the height is known before there is anywhere to draw them. The title
/// goes on the top line of the panel.
pub struct Sheet(Vec<(Option<Line>, Role)>, String);

impl Sheet {
    pub fn new(writer: &mut Writer, app: &str, choice: &Choice) -> Self {
        let mut words = words(app, choice).into_iter();
        let title = words.next().map(|(text, _)| text).unwrap_or_default();
        let lines = words
            .map(|(text, role)| {
                let (size, most, bold) = match role {
                    Role::What => (15.0, 3, true),
                    Role::Chosen => (14.0, 1, true),
                    _ => (13.0, 2, false),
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
                Role::Title | Role::Chosen => colors.accent,
                Role::Quiet | Role::Gap => colors.muted,
                Role::What => colors.text,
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
