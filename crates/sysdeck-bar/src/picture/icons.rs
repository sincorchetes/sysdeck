//! The icons of the tray, in a row right before the words on the right.

use sysdeck_canvas::{Canvas, color};
use sysdeck_tray::{Image, WANTED};

use super::{GAP, HEIGHT, Icon, Painter};

/// What each icon takes of the row: its picture and the room around it.
pub const SLOT: f32 = 26.0;

fn draw(canvas: &mut Canvas<'_>, image: &Image, at: (i32, i32), side: u32) {
    canvas.image(at.0, at.1, side, (image.width, image.height), &image.pixels);
}

impl Painter {
    /// Draws the icons so that the last ends `GAP` before `words`, remembers where each is, and
    /// returns where the row starts (`words` itself when there is none).
    pub(super) fn tray(&mut self, canvas: &mut Canvas<'_>, words: f32, icons: &[Icon<'_>]) -> f32 {
        self.spans.clear();
        if icons.is_empty() {
            return words;
        }
        let width = canvas.width() as f32;
        let start = words - GAP / 2.0 - SLOT * icons.len() as f32;
        let top = i32::try_from(HEIGHT.saturating_sub(WANTED) / 2).unwrap_or(0);
        for (at, icon) in icons.iter().enumerate() {
            let left = start + SLOT * at as f32;
            self.spans.push((width - left - SLOT, width - left));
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
        start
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
