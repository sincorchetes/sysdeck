//! The pixels, and the two things all the shapes are made of: rectangles and thick lines.
//! Pixels are four bytes each, blue, green, red and alpha, as `wl_shm` reads them.

use crate::model::{Point, Rgb};

/// The most steps of one line: twice the largest picture.
const LONGEST_LINE: i64 = 32_768;

pub struct Surface<'a> {
    pixels: &'a mut [u8],
    width: u32,
    height: u32,
}

impl<'a> Surface<'a> {
    /// `None` unless `pixels` is exactly four bytes for each pixel of that size.
    pub fn new(pixels: &'a mut [u8], width: u32, height: u32) -> Option<Self> {
        let wanted = u64::from(width)
            .checked_mul(u64::from(height))?
            .checked_mul(4)?;
        (u64::try_from(pixels.len()).ok()? == wanted).then_some(Self {
            pixels,
            width,
            height,
        })
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    /// The bytes, for whoever draws its own way (text): rows of `width` pixels.
    pub fn bytes(&mut self) -> &mut [u8] {
        self.pixels
    }

    fn start(&self, x: u32, y: u32) -> usize {
        (y as usize * self.width as usize + x as usize) * 4
    }

    /// The pixel at a place, `None` outside.
    pub fn pixel(&self, x: i32, y: i32) -> Option<[u8; 4]> {
        let (x, y) = (u32::try_from(x).ok()?, u32::try_from(y).ok()?);
        if x >= self.width || y >= self.height {
            return None;
        }
        let start = self.start(x, y);
        self.pixels[start..start + 4].try_into().ok()
    }

    pub fn set(&mut self, x: u32, y: u32, color: [u8; 4]) {
        if x < self.width && y < self.height {
            let start = self.start(x, y);
            self.pixels[start..start + 4].copy_from_slice(&color);
        }
    }

    /// The rows from `top` to `bottom` and the columns from `left` to `right`, both included,
    /// as much of them as there is of the picture.
    pub fn fill(&mut self, (left, top): (i32, i32), (right, bottom): (i32, i32), color: Rgb) {
        let value = [color[2], color[1], color[0], 0xff];
        let last_x = i64::from(self.width.saturating_sub(1));
        let last_y = i64::from(self.height.saturating_sub(1));
        let first_x = i64::from(left).max(0);
        let end_x = i64::from(right).min(last_x);
        for y in i64::from(top).max(0)..=i64::from(bottom).min(last_y) {
            for x in first_x..=end_x {
                // Both are inside: the bounds above are those of the picture.
                self.set(x as u32, y as u32, value);
            }
        }
    }

    /// A round dot of `width` pixels across, around a point.
    pub fn dot(&mut self, at: Point, width: u32, color: Rgb) {
        let radius = f64::from(width) / 2.0;
        let reach = radius.floor() as i32;
        for step in -reach..=reach {
            let half = (radius * radius - f64::from(step * step)).max(0.0).sqrt() as i32;
            let y = at.y.saturating_add(step);
            self.fill(
                (at.x.saturating_sub(half), y),
                (at.x.saturating_add(half), y),
                color,
            );
        }
    }

    /// A line from one point to the other, as thick as `width`.
    pub fn line(&mut self, from: Point, to: Point, width: u32, color: Rgb) {
        let (mut x, mut y) = (i64::from(from.x), i64::from(from.y));
        let (end_x, end_y) = (i64::from(to.x), i64::from(to.y));
        let (across, down) = ((end_x - x).abs(), -(end_y - y).abs());
        let (step_x, step_y) = ((end_x - x).signum(), (end_y - y).signum());
        // A document keeps its points in the picture; this is for whoever does not.
        if across.max(-down) > LONGEST_LINE {
            return;
        }
        let mut error = across + down;
        // One step for each pixel of the longer side, and the first: the loop cannot go on.
        for _ in 0..=across.max(-down) {
            // Both are between the two points, which are `i32`.
            self.dot(Point::new(x as i32, y as i32), width, color);
            let twice = 2 * error;
            if twice >= down {
                error += down;
                x += step_x;
            }
            if twice <= across {
                error += across;
                y += step_y;
            }
        }
    }
}

#[cfg(test)]
mod tests;
