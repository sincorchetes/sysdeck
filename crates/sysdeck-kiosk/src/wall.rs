//! Every connected output shows the same picture (`docs/design/kiosk.md`, "Outputs"): the size of the
//! smallest output is the size of the picture that the client draws, and each of the others shows it scaled
//! up to its own mode, with what changed written again and nothing else. Smallest and not largest because a
//! picture scaled up stays legible (a pixel becomes several) and one scaled down by the nearest pixel does
//! not (the text of a 4K picture on a laptop screen is lost), and because it is the least to draw and to copy.

use std::io;
use std::time::Duration;

use sysdeck_kiosk_wayland::damage::{BYTES_PER_PIXEL, Rect};

use crate::bench::Screen;
use crate::scale::{map_rect, nearest};

/// A screen of the wall, and the picture as it is on it when it is not of the size of the picture.
struct Shown<S> {
    screen: S,
    /// The picture scaled to this screen, kept from one frame to the next so that only what changed is
    /// scaled again. `None` until the first frame, and for a screen that is the size of the picture.
    scaled: Option<Vec<u8>>,
}

pub struct Wall<S> {
    screens: Vec<Shown<S>>,
    size: (u32, u32),
}

impl<S: Screen> Wall<S> {
    /// The wall of these screens, or `None` if there are none. The smallest sets the size of the picture.
    pub fn new(screens: Vec<S>) -> Option<Self> {
        let size = screens
            .iter()
            .map(Screen::size)
            .min_by_key(|(width, height)| u64::from(*width).saturating_mul(u64::from(*height)))?;
        let screens = screens
            .into_iter()
            .map(|screen| Shown {
                screen,
                scaled: None,
            })
            .collect();
        Some(Self { screens, size })
    }

    pub fn len(&self) -> usize {
        self.screens.len()
    }
}

fn out_of_bounds() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidInput,
        "a picture does not fit its screen",
    )
}

impl<S: Screen> Shown<S> {
    fn present(
        &mut self,
        picture: &[u8],
        stride: usize,
        size: (u32, u32),
        damage: &[Rect],
    ) -> io::Result<Duration> {
        let own = self.screen.size();
        if own == size {
            return self.screen.present(picture, stride, damage);
        }
        let own_stride = usize::try_from(own.0)
            .ok()
            .and_then(|width| width.checked_mul(BYTES_PER_PIXEL))
            .ok_or_else(out_of_bounds)?;
        let bytes = usize::try_from(own.1)
            .ok()
            .and_then(|height| height.checked_mul(own_stride))
            .ok_or_else(out_of_bounds)?;
        // The first time the whole picture is scaled, and from then on what changed.
        let first = self.scaled.is_none();
        let buffer = self.scaled.get_or_insert_with(|| vec![0; bytes]);
        let whole = [Rect::full(size)];
        let changed = if first { &whole[..] } else { damage };
        let areas: Vec<Rect> = changed
            .iter()
            .map(|rect| map_rect(*rect, size, own))
            .collect();
        for area in &areas {
            nearest(picture, stride, size, buffer, own_stride, own, *area)
                .map_err(|_| out_of_bounds())?;
        }
        self.screen.present(buffer, own_stride, &areas)
    }
}

impl<S: Screen> Screen for Wall<S> {
    fn size(&self) -> (u32, u32) {
        self.size
    }

    /// The slowest of the screens: what is drawn is paced to it.
    fn refresh_hz(&self) -> u32 {
        self.screens
            .iter()
            .map(|shown| shown.screen.refresh_hz())
            .min()
            .unwrap_or(0)
    }

    /// Shows the picture on every screen, and says how long the copies took together.
    fn present(&mut self, src: &[u8], stride: usize, damage: &[Rect]) -> io::Result<Duration> {
        let size = self.size;
        let mut copied = Duration::ZERO;
        for shown in &mut self.screens {
            copied = copied.saturating_add(shown.present(src, stride, size, damage)?);
        }
        Ok(copied)
    }
}

#[cfg(test)]
mod tests;
