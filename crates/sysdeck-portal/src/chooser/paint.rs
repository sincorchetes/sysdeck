//! The picture of the window: a panel like the one of the password window, with the screens
//! to choose from. What comes from outside (the name of the program and of the screens) has
//! no control characters and an end.

use rust_i18n::t;
use sysdeck_canvas::{Canvas, Line, SIDE, TOP, Writer, color};
use sysdeck_look::Colors;

use super::choice::{Choice, Item};
use crate::sharer::Wanted;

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

/// The title of the window: to share the screen, or to take a picture of it.
fn title(wanted: Wanted) -> String {
    if wanted.picture {
        t!("portal.title_picture").into_owned()
    } else {
        t!("portal.title").into_owned()
    }
}

/// What the program says it asks for, as the first line: the screen, a window, or either.
fn asks(app: &str, wanted: Wanted) -> String {
    if wanted.picture {
        return t!("portal.asks_picture", app = app).into_owned();
    }
    match (wanted.screens, wanted.windows) {
        (true, true) => t!("portal.asks_either", app = app),
        (false, true) => t!("portal.asks_window", app = app),
        _ => t!("portal.asks", app = app),
    }
    .into_owned()
}

/// A line of the list: what is shared, its number, and what tells it from the others.
/// `ticked` is whether it is marked, when several may be shared.
fn line(item: &Item, index: usize, chosen: bool, ticked: Option<bool>) -> String {
    let mark = if chosen { MARK } else { NO_MARK };
    let mark = match ticked {
        Some(true) => format!("{mark}[x]"),
        Some(false) => format!("{mark}[ ]"),
        None => mark.to_string(),
    };
    let number = index.saturating_add(1);
    match item {
        Item::Screen(screen) => {
            let (wide, high) = screen.size;
            format!("{mark} {number}  {}  {wide}x{high}", clean(&screen.name))
        }
        Item::Window(window) => {
            let title = clean(&window.title);
            match clean(&window.app_id).as_str() {
                "" => format!("{mark} {number}  {title}"),
                app => format!("{mark} {number}  {title} — {app}"),
            }
        }
    }
}

/// The lines of the window, from the top. `app` is what the program calls itself, which may be
/// nothing, and cannot be trusted: the user decides by what they see on the list.
pub fn words(app: &str, choice: &Choice, wanted: Wanted) -> Vec<(String, Role)> {
    let app = match clean(app).trim() {
        "" => t!("portal.unknown_app").into_owned(),
        name => name.to_owned(),
    };
    let mut lines = vec![
        (title(wanted), Role::Title),
        (asks(&app, wanted), Role::What),
        (String::new(), Role::Gap),
    ];
    for (index, item) in choice.items().iter().enumerate() {
        let chosen = Some(index) == choice.selected();
        let ticked = choice.is_several().then(|| choice.is_marked(index));
        lines.push((
            line(item, index, chosen, ticked),
            if chosen { Role::Chosen } else { Role::Quiet },
        ));
    }
    lines.push((String::new(), Role::Gap));
    let help = match (choice.is_several(), wanted.picture) {
        (true, _) => t!("portal.help_several"),
        (false, true) => t!("portal.help_picture"),
        (false, false) => t!("portal.help"),
    };
    lines.push((help.into_owned(), Role::Quiet));
    lines
}

/// The lines shaped, so the height is known before there is anywhere to draw them. The title
/// goes on the top line of the panel.
pub struct Sheet(Vec<(Option<Line>, Role)>, String);

impl Sheet {
    pub fn new(writer: &mut Writer, app: &str, choice: &Choice, wanted: Wanted) -> Self {
        let mut words = words(app, choice, wanted).into_iter();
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

    /// The thing of the list under a height of the window (in logical pixels, from its top).
    /// The first two lines are the question and a gap; what follows the list is not on it, so
    /// the caller keeps the index to the number of things.
    pub fn row_at(&self, y: f64) -> Option<usize> {
        let mut top = f64::from(TOP + PADDING);
        for (position, (line, _)) in self.0.iter().enumerate() {
            let next = top + f64::from(tall(line.as_ref()));
            if (top..next).contains(&y) {
                return position.checked_sub(2);
            }
            top = next;
        }
        None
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
