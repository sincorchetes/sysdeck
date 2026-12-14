//! Pictures (the icons of the tray) drawn into the canvas.

use crate::Canvas;

impl Canvas<'_> {
    /// Draws a picture of `source` pixels (`ARGB8888`, the color already multiplied by the
    /// alpha) as a square of `side` pixels with its corner at `left`, `top`. A larger picture
    /// is shrunk by the average of the pixels each one covers. What falls outside the canvas
    /// is not drawn.
    pub fn image(&mut self, left: i32, top: i32, side: u32, source: (u32, u32), pixels: &[u8]) {
        let (wide, high) = (source.0 as usize, source.1 as usize);
        let side = (side as usize).saturating_mul(self.scale() as usize);
        if side == 0 || wide == 0 || high == 0 || pixels.len() < wide.saturating_mul(high) * 4 {
            return;
        }
        let scale = i64::from(self.scale());
        let (left, top) = (i64::from(left) * scale, i64::from(top) * scale);
        let same_size = wide == side && high == side;
        for y in 0..side {
            for x in 0..side {
                let pixel = if same_size {
                    let start = (y * wide + x) * 4;
                    [
                        pixels[start],
                        pixels[start + 1],
                        pixels[start + 2],
                        pixels[start + 3],
                    ]
                } else {
                    average(pixels, (wide, high), side, (x, y))
                };
                // Nothing to put over what is there.
                if pixel != [0; 4] {
                    self.over(left + x as i64, top + y as i64, pixel);
                }
            }
        }
    }

    /// Puts a pixel whose color is already multiplied by its alpha over what is there.
    fn over(&mut self, x: i64, y: i64, [b, g, r, a]: [u8; 4]) {
        let (Ok(x), Ok(y)) = (usize::try_from(x), usize::try_from(y)) else {
            return;
        };
        let width = self.row();
        if x >= width {
            return;
        }
        let start = y.saturating_mul(width).saturating_add(x).saturating_mul(4);
        if let Some(pixel) = self.pixels.get_mut(start..start.saturating_add(3)) {
            for (under, over) in pixel.iter_mut().zip([b, g, r]) {
                let kept = u16::from(*under) * (255 - u16::from(a)) / 255;
                *under = u8::try_from(kept + u16::from(over)).unwrap_or(u8::MAX);
            }
        }
    }
}

/// The pixels of a picture `size` wide and high that a pixel `at` of a square of `side` covers,
/// averaged. At least one is taken, so a picture shown larger than it is repeats its pixels.
fn average(pixels: &[u8], size: (usize, usize), side: usize, at: (usize, usize)) -> [u8; 4] {
    let span = |n: usize, whole: usize| {
        let from = n * whole / side;
        (from, ((n + 1) * whole / side).max(from + 1).min(whole))
    };
    let ((from_x, to_x), (from_y, to_y)) = (span(at.0, size.0), span(at.1, size.1));
    let covered = ((to_x - from_x) * (to_y - from_y)).max(1);
    let mut sum = [0_usize; 4];
    for y in from_y..to_y {
        for x in from_x..to_x {
            let start = (y * size.0 + x) * 4;
            for (total, byte) in sum.iter_mut().zip(&pixels[start..start + 4]) {
                *total += usize::from(*byte);
            }
        }
    }
    sum.map(|total| u8::try_from(total / covered).unwrap_or(u8::MAX))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_opaque_picture_replaces_what_is_under_it() {
        let mut surface = [9u8; 16];
        // Blue, green, red, then white; two by two drawn at its own size.
        let picture = [
            255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255,
        ];
        Canvas::new(&mut surface, 2).image(0, 0, 2, (2, 2), &picture);
        // The alpha of the surface is its own: the picture sets only the colors.
        let colors =
            |bytes: &[u8]| -> Vec<u8> { bytes.chunks(4).flat_map(|p| p[..3].to_vec()).collect() };
        assert_eq!(colors(&surface), colors(&picture));
    }

    #[test]
    fn a_picture_at_its_own_size_is_what_its_average_would_give() {
        let picture: Vec<u8> = (0..64u8).map(|n| n.wrapping_mul(37)).collect();
        let (mut direct, mut shrunk) = ([5u8; 64], [5u8; 64]);
        Canvas::new(&mut direct, 4).image(0, 0, 4, (4, 4), &picture);
        // The same pixels through the average: each covers exactly one.
        for (at, pixel) in shrunk.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let [b, g, r, a] = average(&picture, (4, 4), 4, (at % 4, at / 4));
            for (under, over) in pixel.iter_mut().zip([b, g, r]) {
                let kept = u16::from(*under) * (255 - u16::from(a)) / 255;
                *under = u8::try_from(kept + u16::from(over)).unwrap_or(u8::MAX);
            }
        }
        let colors = |s: &[u8]| -> Vec<u8> { s.chunks(4).flat_map(|p| p[..3].to_vec()).collect() };
        assert_eq!(colors(&direct), colors(&shrunk));
    }

    #[test]
    fn clearing_makes_every_pixel_transparent() {
        let mut surface = [9u8; 8];
        Canvas::new(&mut surface, 2).clear();
        assert_eq!(surface, [0; 8]);
    }

    #[test]
    fn a_clear_pixel_leaves_what_is_under_it() {
        let mut surface = [9u8; 4];
        Canvas::new(&mut surface, 1).image(0, 0, 1, (1, 1), &[0, 0, 0, 0]);
        assert_eq!(surface, [9; 4]);
    }

    #[test]
    fn a_larger_picture_is_shrunk_by_the_average() {
        let mut surface = [0u8; 4];
        let picture = [200, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0, 255, 200, 0, 0, 255];
        Canvas::new(&mut surface, 1).image(0, 0, 1, (2, 2), &picture);
        assert_eq!(surface[0], 100);
    }

    #[test]
    fn what_falls_outside_or_is_too_short_is_not_drawn() {
        let mut surface = [9u8; 4];
        let white = [255u8; 4];
        Canvas::new(&mut surface, 1).image(1, 0, 1, (1, 1), &white);
        Canvas::new(&mut surface, 1).image(-1, 0, 1, (1, 1), &white);
        Canvas::new(&mut surface, 1).image(0, 0, 1, (2, 2), &white);
        assert_eq!(surface, [9; 4]);
    }

    #[test]
    fn at_a_scale_the_picture_covers_that_many_pixels_each() {
        let mut surface = [0u8; 64];
        Canvas::scaled(&mut surface, 2, 2).image(0, 0, 1, (1, 1), &[7, 7, 7, 255]);
        let painted: Vec<usize> = (0..16).filter(|at| surface[at * 4] == 7).collect();
        assert_eq!(painted, [0, 1, 4, 5]);
    }
}
