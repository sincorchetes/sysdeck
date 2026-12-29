//! What to copy into a buffer that is two frames old.

use sysdeck_kiosk_wayland::damage::Rect;

/// More rectangles than this are worth less than one copy of the whole picture.
pub const MAX_RECTS: usize = 16;

/// The damage of each frame, and how many frames were shown: a buffer that has never been
/// shown, or that was last drawn two frames ago, is out of date by more than this frame.
#[derive(Default)]
pub struct History {
    previous: Vec<Rect>,
    shown: u8,
}

impl History {
    /// The rectangles to copy into the back buffer for a frame with `damage`.
    pub fn next(&mut self, damage: &[Rect], size: (u32, u32)) -> Vec<Rect> {
        let total = damage.len().saturating_add(self.previous.len());
        let rects = if self.shown < 2 || total > MAX_RECTS {
            vec![Rect::full(size)]
        } else {
            damage
                .iter()
                .chain(self.previous.iter())
                .map(|rect| rect.clamped(size))
                .filter(|rect| !rect.is_empty())
                .collect()
        };
        self.previous = damage.to_vec();
        self.shown = self.shown.saturating_add(1);
        rects
    }
}

#[cfg(test)]
mod tests;
