//! What is done to the pixels that are already there: blocks and blur.

use crate::model::Point;
use crate::surface::Surface;

/// The side of a block of pixelated pixels.
const BLOCK: u32 = 10;
/// How far a blurred pixel looks to each side, and how many times it is done.
const REACH: usize = 6;
const PASSES: usize = 2;

/// The part of the picture two corners say, as columns and rows: `(first, last + 1)` each.
fn region(surface: &Surface, from: Point, to: Point) -> Option<((u32, u32), (u32, u32))> {
    let span = |a: i32, b: i32, side: u32| {
        let first = u32::try_from(a.min(b).max(0)).ok()?;
        let end = u32::try_from(a.max(b).saturating_add(1)).ok()?.min(side);
        (first < end).then_some((first, end))
    };
    Some((
        span(from.x, to.x, surface.width())?,
        span(from.y, to.y, surface.height())?,
    ))
}

/// Every block of the area becomes the average of its pixels.
pub fn pixelate(surface: &mut Surface, from: Point, to: Point) {
    let Some(((left, right), (top, bottom))) = region(surface, from, to) else {
        return;
    };
    for block_top in (top..bottom).step_by(BLOCK as usize) {
        let block_bottom = (block_top + BLOCK).min(bottom);
        for block_left in (left..right).step_by(BLOCK as usize) {
            let block_right = (block_left + BLOCK).min(right);
            let places = || {
                (block_top..block_bottom)
                    .flat_map(|y| (block_left..block_right).map(move |x| (x, y)))
            };
            let mut sums = [0u32; 3];
            let mut count = 0;
            for (x, y) in places() {
                let pixel = surface.pixel(x as i32, y as i32).unwrap_or_default();
                sums.iter_mut()
                    .zip(pixel)
                    .for_each(|(sum, byte)| *sum += u32::from(byte));
                count += 1;
            }
            let [blue, green, red] = sums.map(|sum| (sum / count) as u8);
            for (x, y) in places() {
                surface.set(x, y, [blue, green, red, 0xff]);
            }
        }
    }
}

/// The area blurred with a box that slides over it, rows and then columns, twice.
pub fn blur(surface: &mut Surface, from: Point, to: Point) {
    let Some(((left, right), (top, bottom))) = region(surface, from, to) else {
        return;
    };
    let (wide, high) = ((right - left) as usize, (bottom - top) as usize);
    let mut rows: Vec<[u8; 3]> = Vec::with_capacity(wide * high);
    for y in top..bottom {
        for x in left..right {
            let [blue, green, red, _] = surface.pixel(x as i32, y as i32).unwrap_or_default();
            rows.push([blue, green, red]);
        }
    }
    for _ in 0..PASSES {
        for row in rows.chunks_exact_mut(wide) {
            smooth(row);
        }
        for column in 0..wide {
            let mut line: Vec<[u8; 3]> = rows.iter().skip(column).step_by(wide).copied().collect();
            smooth(&mut line);
            for (slot, value) in rows.iter_mut().skip(column).step_by(wide).zip(line) {
                *slot = value;
            }
        }
    }
    let mut blurred = rows.into_iter();
    for y in top..bottom {
        for x in left..right {
            if let Some([blue, green, red]) = blurred.next() {
                surface.set(x, y, [blue, green, red, 0xff]);
            }
        }
    }
}

/// Each pixel becomes the average of those within [`REACH`] of it, the edges counting less.
fn smooth(line: &mut [[u8; 3]]) {
    let mut sums = vec![[0u32; 3]; line.len() + 1];
    for (index, pixel) in line.iter().enumerate() {
        for channel in 0..3 {
            sums[index + 1][channel] = sums[index][channel] + u32::from(pixel[channel]);
        }
    }
    for (index, pixel) in line.iter_mut().enumerate() {
        let first = index.saturating_sub(REACH);
        let end = (index + REACH + 1).min(sums.len() - 1);
        let count = (end - first) as u32;
        for channel in 0..3 {
            pixel[channel] = ((sums[end][channel] - sums[first][channel]) / count) as u8;
        }
    }
}

#[cfg(test)]
mod tests;
