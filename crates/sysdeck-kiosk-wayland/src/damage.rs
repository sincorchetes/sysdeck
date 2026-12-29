//! Copying the damaged part of one picture into another: bounded, no panics.

use std::ops::Range;

/// The only format of the scanout: XRGB8888.
pub const BYTES_PER_PIXEL: usize = 4;

/// A rectangle of pixels, in the coordinates of the picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

impl Rect {
    pub fn full(size: (u32, u32)) -> Self {
        Self {
            x: 0,
            y: 0,
            w: size.0,
            h: size.1,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.w == 0 || self.h == 0
    }

    /// The part of the rectangle that is inside a picture of `size`.
    pub fn clamped(self, size: (u32, u32)) -> Self {
        let x = self.x.min(size.0);
        let y = self.y.min(size.1);
        Self {
            x,
            y,
            w: self.w.min(size.0.saturating_sub(x)),
            h: self.h.min(size.1.saturating_sub(y)),
        }
    }
}

/// A buffer is smaller than the rectangle says, or a size does not fit.
#[derive(Debug, PartialEq, Eq)]
pub struct OutOfBounds;

/// Copies `rect` (clamped to `size`) from `src` to `dst`, row by row.
pub fn copy_rect(
    src: &[u8],
    src_stride: usize,
    dst: &mut [u8],
    dst_stride: usize,
    size: (u32, u32),
    rect: Rect,
) -> Result<(), OutOfBounds> {
    let rect = rect.clamped(size);
    if rect.is_empty() {
        return Ok(());
    }
    let x_bytes = bytes(rect.x)?;
    let row_bytes = bytes(rect.w)?;
    let first = usize::try_from(rect.y).map_err(|_| OutOfBounds)?;
    let rows = usize::try_from(rect.h).map_err(|_| OutOfBounds)?;
    let end = first.checked_add(rows).ok_or(OutOfBounds)?;
    for row in first..end {
        let from = span(row, src_stride, x_bytes, row_bytes)
            .and_then(|range| src.get(range))
            .ok_or(OutOfBounds)?;
        let to = span(row, dst_stride, x_bytes, row_bytes)
            .and_then(|range| dst.get_mut(range))
            .ok_or(OutOfBounds)?;
        to.copy_from_slice(from);
    }
    Ok(())
}

fn bytes(pixels: u32) -> Result<usize, OutOfBounds> {
    usize::try_from(pixels)
        .ok()
        .and_then(|p| p.checked_mul(BYTES_PER_PIXEL))
        .ok_or(OutOfBounds)
}

fn span(row: usize, stride: usize, x_bytes: usize, len: usize) -> Option<Range<usize>> {
    let start = row.checked_mul(stride)?.checked_add(x_bytes)?;
    Some(start..start.checked_add(len)?)
}

#[cfg(test)]
mod tests;
