//! What of the picture each buffer lacks, so that a buffer is written only where it differs.
//!
//! `SoftGrid` repaints only the rows that changed, so the picture is kept whole in a **shadow copy**
//! that the program owns, and the buffers of `wl_shm` are written from it. With more than one buffer
//! (the compositor holds one while the next is drawn) each is behind by what was painted while it
//! was away. So each buffer has a set of rows it lacks: a frame adds its rows to every buffer, and
//! writing a buffer takes away what it lacked. A buffer that skipped a frame gets both.
//!
//! The damage told to the compositor is the one of the frame, not what a buffer lacked: what costs
//! on the card is what the compositor takes (`docs/design/kiosk.md`), not this copy in memory.
//! Damage is by whole rows, as `SoftGrid` gives it.

use std::ops::Range;

use sysdeck_softgrid::Rect;
use sysdeck_wayland::shm::MOST_BUFFER;

/// Why a size is not a surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// A side of no pixels.
    Empty,
    /// More bytes than a buffer may have (`MOST_BUFFER`).
    TooBig,
}

/// The shadow copy, and for each buffer the rows it lacks. Rows are of `width * 4` bytes, with no
/// padding.
pub struct Frames {
    width: u32,
    height: u32,
    shadow: Vec<u8>,
    missing: Vec<Vec<bool>>,
}

impl Frames {
    /// For `buffers` buffers, of a surface that is not set yet.
    pub fn new(buffers: usize) -> Self {
        Self {
            width: 0,
            height: 0,
            shadow: Vec::new(),
            missing: vec![Vec::new(); buffers],
        }
    }

    /// Sets the size of the surface in pixels. A new size makes a new shadow copy, which is clear, and
    /// every buffer lacks all of it; the same size changes nothing.
    pub fn resize(&mut self, (width, height): (u32, u32)) -> Result<(), Refused> {
        if width == 0 || height == 0 {
            return Err(Refused::Empty);
        }
        let bytes = (width as usize)
            .checked_mul(height as usize)
            .and_then(|pixels| pixels.checked_mul(4))
            .filter(|bytes| *bytes <= MOST_BUFFER)
            .ok_or(Refused::TooBig)?;
        if (width, height) != (self.width, self.height) {
            (self.width, self.height) = (width, height);
            self.shadow = vec![0; bytes];
            for missing in &mut self.missing {
                *missing = vec![true; height as usize];
            }
        }
        Ok(())
    }

    /// The shadow copy to draw into, and its width in pixels.
    pub fn pixels(&mut self) -> (&mut [u8], u32) {
        (&mut self.shadow, self.width)
    }

    pub fn shadow(&self) -> &[u8] {
        &self.shadow
    }

    /// Paints every pixel of the shadow copy: blue, green, red and the byte that is not looked at.
    /// What `SoftGrid` does not reach (the strip at the right and at the bottom that is less than a
    /// cell) is left this color and not black.
    pub fn fill(&mut self, pixel: [u8; 4]) {
        for each in self.shadow.as_chunks_mut::<4>().0 {
            *each = pixel;
        }
    }

    /// The rows of these rectangles were painted: every buffer lacks them now. What is past the
    /// bottom is left out; a rectangle is taken as the whole of its rows.
    pub fn changed(&mut self, rects: &[Rect]) {
        let rows = self.height as usize;
        for rect in rects {
            let first = rect.top as usize;
            let end = first.saturating_add(rect.height as usize).min(rows);
            for missing in &mut self.missing {
                for row in missing.get_mut(first..end).into_iter().flatten() {
                    *row = true;
                }
            }
        }
    }

    /// What `buffer` lacks, as ranges of bytes of the shadow copy, which are also where they go in the
    /// buffer. Rows one under another are one range. It does not take them away: that is
    /// [`Frames::wrote`], once they were written.
    pub fn due(&self, buffer: usize) -> Vec<Range<usize>> {
        let Some(missing) = self.missing.get(buffer) else {
            return Vec::new();
        };
        let stride = (self.width as usize).saturating_mul(4);
        let mut found: Vec<Range<usize>> = Vec::new();
        for (row, lacks) in missing.iter().enumerate() {
            if !lacks {
                continue;
            }
            let (start, end) = (row.saturating_mul(stride), (row + 1).saturating_mul(stride));
            match found.last_mut() {
                Some(last) if last.end == start => last.end = end,
                _ => found.push(start..end),
            }
        }
        found
    }

    /// `buffer` was written with what [`Frames::due`] said: it lacks nothing now.
    pub fn wrote(&mut self, buffer: usize) {
        if let Some(missing) = self.missing.get_mut(buffer) {
            missing.fill(false);
        }
    }
}

#[cfg(test)]
mod tests;
