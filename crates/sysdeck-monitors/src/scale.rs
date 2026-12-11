//! How large things are on a screen, as a percentage. Chosen from what the screen says of
//! itself, which is not always true.

/// The scales offered, from the smallest.
pub const SCALES: [u16; 7] = [100, 125, 150, 175, 200, 250, 300];

/// A screen this wide, in millimeters, is a television: it is read from across a room.
const TELEVISION: u32 = 700;
/// The height a television is laid out for, whatever its resolution.
const TELEVISION_LINES: u32 = 720;
/// The dots per inch at which a desk screen needs no scale.
const DESK_DENSITY: u32 = 110;
/// Densities outside these are of a size that cannot be true.
const BELIEVABLE: std::ops::RangeInclusive<u32> = 50..=400;
/// Sizes some screens give that are only their shape.
const SHAPES: [(u32, u32); 5] = [(16, 9), (16, 10), (160, 90), (160, 100), (0, 0)];

/// The scale for a screen of these pixels and millimeters.
pub fn automatic(pixels: (u16, u16), millimeters: (u32, u32)) -> u16 {
    let (width, height) = (u32::from(pixels.0), u32::from(pixels.1));
    let (wide, _) = millimeters;
    if SHAPES.contains(&millimeters) || wide == 0 {
        return 100;
    }
    if wide >= TELEVISION {
        let percent = height.saturating_mul(100) / TELEVISION_LINES;
        return nearest(percent);
    }
    // 25.4 millimeters to an inch.
    let density = width.saturating_mul(254) / wide.saturating_mul(10);
    if !BELIEVABLE.contains(&density) {
        return 100;
    }
    nearest(density.saturating_mul(100) / DESK_DENSITY)
}

/// The offered scale closest to a percentage.
fn nearest(percent: u32) -> u16 {
    SCALES
        .into_iter()
        .min_by_key(|scale| u32::from(*scale).abs_diff(percent))
        .unwrap_or(100)
}

/// The next offered scale up or down from this one; the last one stays at the ends.
pub fn step(from: u16, larger: bool) -> u16 {
    let next = if larger {
        SCALES.into_iter().find(|scale| *scale > from)
    } else {
        SCALES.into_iter().rev().find(|scale| *scale < from)
    };
    next.unwrap_or(from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn laptops_and_monitors_by_how_dense_they_are() {
        // 24" and 27" desk monitors.
        assert_eq!(automatic((1920, 1080), (531, 299)), 100);
        assert_eq!(automatic((2560, 1440), (597, 336)), 100);
        assert_eq!(automatic((3840, 2160), (597, 336)), 150);
        // 15.6", 14" and a dense 14" laptop.
        assert_eq!(automatic((1920, 1080), (344, 194)), 125);
        assert_eq!(automatic((1920, 1200), (301, 188)), 150);
        assert_eq!(automatic((2880, 1800), (301, 188)), 200);
    }

    #[test]
    fn a_television_is_larger_than_its_size_alone_would_say() {
        assert_eq!(automatic((1920, 1080), (1210, 680)), 150);
        assert_eq!(automatic((3840, 2160), (1210, 680)), 300);
        assert_eq!(automatic((1280, 720), (700, 390)), 100);
        assert_eq!(automatic((3840, 2160), (699, 390)), 125);
    }

    #[test]
    fn a_size_that_cannot_be_true_leaves_things_as_they_are() {
        for shape in SHAPES {
            assert_eq!(automatic((3840, 2160), shape), 100, "{shape:?}");
        }
        assert_eq!(automatic((1920, 1080), (0, 300)), 100);
        // Absurdly dense, and absurdly coarse.
        assert_eq!(automatic((3840, 2160), (100, 60)), 100);
        assert_eq!(automatic((640, 480), (500, 300)), 100);
    }

    #[test]
    fn a_step_goes_to_the_next_scale_and_stops_at_the_ends() {
        assert_eq!(step(100, true), 125);
        assert_eq!(step(150, false), 125);
        assert_eq!(step(110, true), 125);
        assert_eq!(step(110, false), 100);
        assert_eq!(step(300, true), 300);
        assert_eq!(step(100, false), 100);
    }
}
