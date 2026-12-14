//! The icons of the tray, in a row where the user chose: after the workspaces, in the middle of
//! the bar, or right before the words on the right.

use sysdeck_canvas::{Canvas, color};
use sysdeck_core::bar_tray::TrayPosition;
use sysdeck_tray::{Image, WANTED};

use super::{GAP, HEIGHT, Icon, Painter};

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

impl Painter {
    /// Draws the icons where `self.position` says, between `room.0` and the words that start at
    /// `room.1`, remembers where each is, and returns where the row starts and ends (`None`
    /// when there is none).
    pub(super) fn tray(
        &mut self,
        canvas: &mut Canvas<'_>,
        room: (f32, f32),
        icons: &[Icon<'_>],
    ) -> Option<(f32, f32)> {
        let width = canvas.width();
        let mut spans = Vec::new();
        if icons.is_empty() {
            self.remember(width, spans);
            return None;
        }
        let total = SLOT * icons.len() as f32;
        let start = row_start(self.position, room, width as f32, total);
        let top = i32::try_from(HEIGHT.saturating_sub(WANTED) / 2).unwrap_or(0);
        for (at, icon) in icons.iter().enumerate() {
            let left = start + SLOT * at as f32;
            spans.push((left, left + SLOT));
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
        self.remember(width, spans);
        Some((start, start + total))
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
