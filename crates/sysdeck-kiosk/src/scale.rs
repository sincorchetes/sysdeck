//! The same picture on a screen of another size: nearest pixel, only where the picture changed.
//!
//! A pixel of the screen takes the pixel of the picture that it lands on (`x * from / to`, rounded down), so
//! what changed in a rectangle of the picture is exactly the rectangle of the screen that `map_rect`
//! says, and nothing else has to be written again. Bounded: a buffer that is too small is an error, and
//! no size can make an index or a product overflow.

use sysdeck_kiosk_wayland::damage::{BYTES_PER_PIXEL, OutOfBounds, Rect};

/// The pixels of the screen that take a pixel of `rect`, a rectangle of a picture of size `from`, on a
/// screen of size `to`: the first that lands in it, to the first that lands past it.
pub fn map_rect(rect: Rect, from: (u32, u32), to: (u32, u32)) -> Rect {
    let rect = rect.clamped(from);
    let (x0, x1) = span(rect.x, rect.w, from.0, to.0);
    let (y0, y1) = span(rect.y, rect.h, from.1, to.1);
    Rect {
        x: x0,
        y: y0,
        w: x1.saturating_sub(x0),
        h: y1.saturating_sub(y0),
    }
}

/// `ceil(start * to / from)` and `ceil((start + len) * to / from)`, in 64 bits, cut to `to`.
fn span(start: u32, len: u32, from: u32, to: u32) -> (u32, u32) {
    let ceil = |position: u64| -> u32 {
        let scaled = position
            .saturating_mul(u64::from(to))
            .div_ceil(u64::from(from.max(1)));
        u32::try_from(scaled.min(u64::from(to))).unwrap_or(to)
    };
    let first = u64::from(start);
    (ceil(first), ceil(first.saturating_add(u64::from(len))))
}

/// Writes into `dst` (a screen of size `to`, `dst_stride` bytes a row) the pixels of `rect`, a rectangle of
/// the screen, taken from `src` (a picture of size `from`, `src_stride` bytes a row).
pub fn nearest(
    src: &[u8],
    src_stride: usize,
    from: (u32, u32),
    dst: &mut [u8],
    dst_stride: usize,
    to: (u32, u32),
    rect: Rect,
) -> Result<(), OutOfBounds> {
    let rect = rect.clamped(to);
    if rect.is_empty() || from.0 == 0 || from.1 == 0 {
        return Ok(());
    }
    let columns = (rect.x..rect.x.saturating_add(rect.w))
        .map(|x| source(x, from.0, to.0)?.checked_mul(BYTES_PER_PIXEL))
        .collect::<Option<Vec<usize>>>()
        .ok_or(OutOfBounds)?;
    for y in rect.y..rect.y.saturating_add(rect.h) {
        let src_row = source(y, from.1, to.1).ok_or(OutOfBounds)?;
        let from_row = row(src, src_row, src_stride, from.0)?;
        let to_row = row_mut(dst, y, dst_stride, to.0)?;
        let first = pixel_offset(rect.x)?;
        for (index, column) in columns.iter().enumerate() {
            let at = first
                .checked_add(index.checked_mul(BYTES_PER_PIXEL).ok_or(OutOfBounds)?)
                .ok_or(OutOfBounds)?;
            let pixel = from_row
                .get(*column..column.checked_add(BYTES_PER_PIXEL).ok_or(OutOfBounds)?)
                .ok_or(OutOfBounds)?;
            to_row
                .get_mut(at..at.checked_add(BYTES_PER_PIXEL).ok_or(OutOfBounds)?)
                .ok_or(OutOfBounds)?
                .copy_from_slice(pixel);
        }
    }
    Ok(())
}

/// The pixel of the picture (its column or its row) that the pixel `at` of the screen takes.
fn source(at: u32, from: u32, to: u32) -> Option<usize> {
    let pixel = u64::from(at)
        .checked_mul(u64::from(from))?
        .checked_div(u64::from(to))?;
    usize::try_from(pixel).ok()
}

fn pixel_offset(x: u32) -> Result<usize, OutOfBounds> {
    usize::try_from(x)
        .ok()
        .and_then(|x| x.checked_mul(BYTES_PER_PIXEL))
        .ok_or(OutOfBounds)
}

fn row(buffer: &[u8], y: usize, stride: usize, width: u32) -> Result<&[u8], OutOfBounds> {
    let start = y.checked_mul(stride).ok_or(OutOfBounds)?;
    let len = pixel_offset(width)?;
    buffer
        .get(start..start.checked_add(len).ok_or(OutOfBounds)?)
        .ok_or(OutOfBounds)
}

fn row_mut(buffer: &mut [u8], y: u32, stride: usize, width: u32) -> Result<&mut [u8], OutOfBounds> {
    let start = usize::try_from(y)
        .ok()
        .and_then(|y| y.checked_mul(stride))
        .ok_or(OutOfBounds)?;
    let len = pixel_offset(width)?;
    buffer
        .get_mut(start..start.checked_add(len).ok_or(OutOfBounds)?)
        .ok_or(OutOfBounds)
}

#[cfg(test)]
mod tests;
