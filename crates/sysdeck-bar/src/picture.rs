//! The picture of the bar, and where a click lands on it.

use sysdeck_canvas::{Canvas, Writer, color};
use sysdeck_core::bar_tray::{DEFAULT_OVERLAY_PERCENT, TrayPosition};
use sysdeck_indicators::Icon as Mark;
use sysdeck_look::Colors;
use sysdeck_tray::Image;

mod icons;
pub use icons::SLOT;
pub use tip::Tip;
mod menu;
mod tip;

pub const HEIGHT: u32 = 24;
/// The width of the button of a workspace.
const BUTTON: u32 = 28;
const SIZE: f32 = 13.0;
/// From the top of the bar to the top of a line of that size.
const TOP: i32 = 3;
const MARGIN: f32 = 10.0;
/// Between what is playing and the words on the right.
const GAP: f32 = 24.0;
/// Less room than this and what is playing is not shown.
const LEAST: f32 = 60.0;

/// What the right of the bar says.
#[derive(Debug, Clone, Copy, Default)]
pub struct Said<'a> {
    /// The battery, the day and the time.
    pub words: &'a str,
    /// What is playing.
    pub song: Option<&'a str>,
    /// That the screen is being seen.
    pub notice: Option<&'a str>,
    /// The icons of the tray.
    pub icons: &'a [Icon<'a>],
    /// The indicators: Wi-Fi, sound...
    pub marks: &'a [Mark],
}

/// An icon of the tray: its picture (none for an app that gave no usable one) and the small
/// picture over its corner.
#[derive(Debug, Clone, Copy, Default)]
pub struct Icon<'a> {
    pub picture: Option<&'a Image>,
    pub overlay: Option<&'a Image>,
}

pub struct Button<'a> {
    pub name: &'a str,
    pub active: bool,
}

/// Which button is at `x`.
pub fn button_at(x: f64, buttons: usize) -> Option<usize> {
    if x < 0.0 {
        return None;
    }
    // A conversion from a float saturates.
    let at = (x / f64::from(BUTTON)) as usize;
    (at < buttons).then_some(at)
}

pub struct Painter {
    writer: Writer,
    /// Those of the profile of the user.
    pub colors: Colors,
    /// Where each icon of the tray was drawn, as the two sides of it, for each width of bar
    /// that was drawn: a screen of another width has them somewhere else.
    spans: Vec<(u32, Vec<(f32, f32)>)>,
    /// How large the badge over the corner of an icon is, in percent of the icon.
    pub overlay_percent: u8,
    /// Where the icons of the tray are.
    pub position: TrayPosition,
    /// Where the indicators are.
    pub indicators_position: TrayPosition,
}

impl Painter {
    pub fn new(colors: Colors) -> Self {
        Self {
            writer: Writer::new(),
            colors,
            spans: Vec::new(),
            overlay_percent: DEFAULT_OVERLAY_PERCENT,
            position: TrayPosition::default(),
            indicators_position: TrayPosition::default(),
        }
    }

    /// Fills a canvas as high as [`HEIGHT`]. The notice that the screen is seen goes before the
    /// words, and what is playing before that, where there is room for it.
    pub fn paint(&mut self, canvas: &mut Canvas<'_>, buttons: &[Button<'_>], said: Said<'_>) {
        let width = canvas.width();
        canvas.fill(color(self.colors.base));
        let lefts = (0..).map(|at: u32| at.saturating_mul(BUTTON));
        for (button, left) in buttons.iter().zip(lefts) {
            self.button(canvas, button, i32::try_from(left).unwrap_or(i32::MAX));
        }
        let line = self.writer.line(said.words, SIZE);
        let left = (width as f32 - line.width() - MARGIN).max(0.0) as i32;
        let text = color(self.colors.text);
        self.writer.draw(canvas, &line, left, TOP, text);
        // What is between the workspaces and the words is shared: the icons of the tray go
        // where the user chose, and the notice and the song take what is left on the right.
        let first = buttons.len() as f32 * BUTTON as f32 + MARGIN;
        let rows = self.tray(canvas, (first, left as f32), said.icons, said.marks);
        let (mut before, mut floor) = (left as f32, first);
        for (position, start, end) in rows {
            if position == TrayPosition::Right {
                before = before.min(start);
            } else {
                floor = floor.max(end + GAP / 2.0);
            }
        }
        if let Some(notice) = said.notice {
            before = self.notice(canvas, (floor, before), notice);
        }
        if let Some(song) = said.song {
            self.song(canvas, (floor, before), song);
        }
    }

    /// Which icon of the tray is at `x` of a bar `width` wide.
    pub fn icon_at(&self, width: u32, x: f64) -> Option<usize> {
        let (_, spans) = self.spans.iter().find(|(w, _)| *w == width)?;
        spans
            .iter()
            .position(|&(left, right)| x >= f64::from(left) && x < f64::from(right))
    }

    /// How far the left side of an icon is from the left edge of a bar `width` wide.
    pub fn icon_left(&self, width: u32, icon: usize) -> Option<f32> {
        let (_, spans) = self.spans.iter().find(|(w, _)| *w == width)?;
        spans.get(icon).map(|&(left, _)| left)
    }

    /// Right before the words, in the color of what is wrong so that it is not missed. It is
    /// not left out for lack of room: it is cut, but it stays. `room` is from where it may start
    /// to where the words (or what is before them) start. Returns where it starts.
    fn notice(&mut self, canvas: &mut Canvas<'_>, room: (f32, f32), text: &str) -> f32 {
        let (start, words) = room;
        let room = (words - GAP - start).max(LEAST);
        let line = self.writer.paragraph(text, SIZE, room, 1, true);
        let left = (words - GAP - line.width()).max(start);
        self.writer
            .draw(canvas, &line, left as i32, TOP, color(self.colors.bad));
        left
    }

    /// Right before the words, cut where it would reach what is on its left.
    fn song(&mut self, canvas: &mut Canvas<'_>, room: (f32, f32), song: &str) {
        let (start, words) = room;
        let end = words - GAP;
        let room = end - start;
        if room < LEAST {
            return;
        }
        let line = self.writer.paragraph(song, SIZE, room, 1, false);
        let left = (end - line.width()).max(start) as i32;
        let ink = color(self.colors.muted);
        self.writer.draw(canvas, &line, left, TOP, ink);
    }

    fn button(&mut self, canvas: &mut Canvas<'_>, button: &Button<'_>, left: i32) {
        let side = i32::try_from(BUTTON).unwrap_or(0);
        let mut ink = color(self.colors.text);
        if button.active {
            let height = i32::try_from(HEIGHT).unwrap_or(0);
            canvas.rectangle(left, 0, side, height, color(self.colors.accent));
            ink = color(self.colors.base);
        }
        let line = self.writer.line(button.name, SIZE);
        let inside = ((BUTTON as f32 - line.width()) / 2.0).max(0.0) as i32;
        self.writer
            .draw(canvas, &line, left.saturating_add(inside), TOP, ink);
    }
}

#[cfg(test)]
mod tests;
