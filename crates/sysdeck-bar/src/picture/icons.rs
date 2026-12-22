//! The icons of the tray, in a row where the user chose: after the workspaces, in the middle of
//! the bar, or right before the words on the right.

use sysdeck_canvas::{Canvas, color};
use sysdeck_core::bar_tray::TrayPosition;
use sysdeck_indicators::{Icon as Mark, Tone};
use sysdeck_tray::{Image, WANTED};

use super::{GAP, HEIGHT, Icon, Painter};

/// The size of the glyph of an indicator, and from the top of the bar to the top of it.
const GLYPH_SIZE: f32 = 15.0;
const GLYPH_TOP: i32 = 2;

/// What each icon takes of the row: its picture and the room around it.
pub const SLOT: f32 = 26.0;
/// The most widths of bar whose icons are remembered: as many as screens.
const MOST_WIDTHS: usize = 8;

fn draw(canvas: &mut Canvas<'_>, image: &Image, at: (i32, i32), side: u32) {
    canvas.image(at.0, at.1, side, (image.width, image.height), &image.pixels);
}

/// Where the row starts. `room` is where it may start and where the words on the right do:
/// the row of the middle is moved in as far as it needs to, and the others go where they go.
fn row_start(position: TrayPosition, room: (f32, f32), width: f32, total: f32) -> f32 {
    let (first, words) = room;
    let last = (words - GAP / 2.0 - total).max(first);
    match position {
        TrayPosition::Left => first,
        TrayPosition::Center => ((width - total) / 2.0).clamp(first, last),
        TrayPosition::Right => words - GAP / 2.0 - total,
    }
}

/// A row of the bar: where the user put it, and the items of it, which are numbered from the
/// first icon of the tray, then the indicators.
type Group = (TrayPosition, std::ops::Range<usize>);

impl Painter {
    /// The rows there are: the tray and the indicators, which share one when the user put
    /// them in the same place.
    fn groups(&self, tray: usize, marks: usize) -> Vec<Group> {
        if tray > 0 && marks > 0 && self.position == self.indicators_position {
            return vec![(self.position, 0..tray + marks)];
        }
        [
            (self.position, 0..tray),
            (self.indicators_position, tray..tray + marks),
        ]
        .into_iter()
        .filter(|(_, items)| !items.is_empty())
        .collect()
    }

    /// Draws the icons of the tray and the indicators where the user put them, between
    /// `room.0` and the words that start at `room.1`, remembers where each is, and returns
    /// where each row is: its place, where it starts and where it ends.
    pub(super) fn tray(
        &mut self,
        canvas: &mut Canvas<'_>,
        room: (f32, f32),
        icons: &[Icon<'_>],
        marks: &[Mark],
    ) -> Vec<(TrayPosition, f32, f32)> {
        let width = canvas.width();
        let mut spans = vec![(0.0, 0.0); icons.len() + marks.len()];
        let mut rows = Vec::new();
        for (position, items) in self.groups(icons.len(), marks.len()) {
            let total = SLOT * items.len() as f32;
            let start = row_start(position, room, width as f32, total);
            for (nth, at) in items.enumerate() {
                let left = start + SLOT * nth as f32;
                spans[at] = (left, left + SLOT);
                match icons.get(at) {
                    Some(icon) => self.item(canvas, icon, left),
                    None => self.mark(canvas, marks[at - icons.len()], left),
                }
            }
            rows.push((position, start, start + total));
        }
        self.remember(width, spans);
        rows
    }

    fn item(&mut self, canvas: &mut Canvas<'_>, icon: &Icon<'_>, left: f32) {
        let top = i32::try_from(HEIGHT.saturating_sub(WANTED) / 2).unwrap_or(0);
        let x = (left + (SLOT - WANTED as f32) / 2.0) as i32;
        match icon.picture {
            Some(image) => draw(canvas, image, (x, top), WANTED),
            None => self.placeholder(canvas, x, top),
        }
        // A badge in the lower right corner, as large as the user chose.
        if let Some(badge) = icon.overlay {
            let side = (WANTED * u32::from(self.overlay_percent) / 100).max(1);
            let corner = i32::try_from(WANTED - side).unwrap_or(0);
            draw(canvas, badge, (x + corner, top + corner), side);
        }
    }

    /// An indicator: its glyph in the color its role has in the profile of the user.
    fn mark(&mut self, canvas: &mut Canvas<'_>, mark: Mark, left: f32) {
        let ink = match mark.tone {
            Tone::Muted => self.colors.muted,
            Tone::Text => self.colors.text,
            Tone::Accent => self.colors.accent,
            Tone::Warn => self.colors.warn,
            Tone::Bad => self.colors.bad,
        };
        let line = self.writer.line(&mark.glyph.to_string(), GLYPH_SIZE);
        let x = (left + (SLOT - line.width()) / 2.0).max(0.0) as i32;
        self.writer.draw(canvas, &line, x, GLYPH_TOP, color(ink));
    }

    fn remember(&mut self, width: u32, spans: Vec<(f32, f32)>) {
        self.spans.retain(|(w, _)| *w != width);
        if self.spans.len() >= MOST_WIDTHS {
            self.spans.remove(0);
        }
        self.spans.push((width, spans));
    }

    /// What an item with no picture shows: a small square in the muted color.
    fn placeholder(&self, canvas: &mut Canvas<'_>, x: i32, top: i32) {
        let side = i32::try_from(WANTED / 2).unwrap_or(0);
        let inset = side / 2;
        canvas.rectangle(x + inset, top + inset, side, side, color(self.colors.muted));
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod marks_tests;
