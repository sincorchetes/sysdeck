//! A picture shown scaled to fit a screen, and centered: what a mirror does with the picture of
//! another screen, and what is done with a fullscreen window that is not the size of its screen.

use sysdeck_compositor::utils::{Logical, Point, Rectangle};

/// What a picture of `source` pixels is scaled by to fit a screen of `target` pixels whole, and
/// where its corner goes to be centered. None if either has no size.
pub fn fit(source: (i32, i32), target: (i32, i32)) -> Option<(f64, (i32, i32))> {
    if source.0 <= 0 || source.1 <= 0 || target.0 <= 0 || target.1 <= 0 {
        return None;
    }
    let scale =
        (f64::from(target.0) / f64::from(source.0)).min(f64::from(target.1) / f64::from(source.1));
    let centered = |target: i32, source: i32| {
        // A conversion from a float saturates.
        ((f64::from(target) - f64::from(source) * scale) / 2.0).round() as i32
    };
    Some((
        scale,
        (centered(target.0, source.0), centered(target.1, source.1)),
    ))
}

/// How a window is shown on an area of another size: scaled by `scale` about the corner of the
/// area, and moved so that it is centered. Places are those of all the screens together.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit {
    pub scale: f64,
    /// The corner of the area, where the window starts before it is scaled.
    pub corner: Point<f64, Logical>,
    /// Where the corner of the window goes once it is scaled and centered.
    pub shown: Point<f64, Logical>,
}

// Places on the screen, in logical pixels: these sums cannot overflow.
#[allow(clippy::arithmetic_side_effects)]
impl Fit {
    /// None if the window is the size of the area, or either has no size: nothing to do then.
    pub fn new(window: (i32, i32), area: Rectangle<i32, Logical>) -> Option<Self> {
        let size = (area.size.w, area.size.h);
        if window == size {
            return None;
        }
        let (scale, (x, y)) = fit(window, size)?;
        let corner = area.loc.to_f64();
        Some(Self {
            scale,
            corner,
            shown: corner + Point::from((f64::from(x), f64::from(y))),
        })
    }

    /// Where a point of the screen falls in the window, as the program that draws it sees it.
    pub fn to_window(self, at: Point<f64, Logical>) -> Point<f64, Logical> {
        let by = at - self.shown;
        self.corner + Point::from((by.x / self.scale, by.y / self.scale))
    }

    /// Where a point of the window, before it is scaled, is on the screen.
    pub fn to_screen(self, at: Point<f64, Logical>) -> Point<f64, Logical> {
        let by = at - self.corner;
        self.shown + Point::from((by.x * self.scale, by.y * self.scale))
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn a_picture_that_fits_exactly_is_neither_scaled_nor_moved() {
        assert_eq!(fit((1920, 1080), (1920, 1080)), Some((1.0, (0, 0))));
    }

    #[test]
    fn a_wide_picture_on_a_smaller_screen_is_made_smaller_and_centered_vertically() {
        let (scale, (x, y)) = fit((3440, 1440), (1920, 1080)).unwrap();
        assert!((scale - 1920.0 / 3440.0).abs() < 1e-9);
        assert_eq!(x, 0);
        // 1440 * 0.558 = 804: 276 left, 138 above.
        assert_eq!(y, 138);
    }

    #[test]
    fn a_picture_on_a_larger_screen_is_made_larger_and_centered_sideways() {
        let (scale, (x, y)) = fit((1280, 720), (1920, 1200)).unwrap();
        assert!((scale - 1.5).abs() < 1e-9);
        assert_eq!((x, y), (0, 60));
        let (scale, (x, y)) = fit((1000, 1000), (1920, 1080)).unwrap();
        assert!((scale - 1.08).abs() < 1e-9);
        assert_eq!((x, y), (420, 0));
    }

    #[test]
    fn a_size_that_is_not_one_gives_nothing() {
        // Any of the four lacking is enough.
        for (source, target) in [
            ((0, 10), (10, 10)),
            ((10, 0), (10, 10)),
            ((10, 10), (0, 10)),
            ((10, 10), (10, 0)),
            ((10, 10), (10, -1)),
            ((-1, 10), (10, 10)),
        ] {
            assert_eq!(fit(source, target), None, "{source:?} {target:?}");
        }
        assert!(fit((1, 1), (1, 1)).is_some());
    }

    fn area(x: i32, y: i32, w: i32, h: i32) -> Rectangle<i32, Logical> {
        Rectangle::new((x, y).into(), (w, h).into())
    }

    #[test]
    fn a_window_of_the_size_of_its_area_needs_no_fit() {
        assert_eq!(Fit::new((1920, 1080), area(0, 0, 1920, 1080)), None);
        assert_eq!(Fit::new((0, 0), area(0, 0, 1920, 1080)), None);
    }

    #[test]
    fn a_laptop_window_on_a_television_is_scaled_and_centered() {
        // 1716x1390 drawn for the laptop, on a television of 3840x2160 that starts at x = 1000.
        let fit = Fit::new((1716, 1390), area(1000, 0, 3840, 2160)).unwrap();
        assert!((fit.scale - 2160.0 / 1390.0).abs() < 1e-9);
        // Its corner goes to the left by the bars at the sides, and not at all down.
        assert!(fit.shown.x > 1000.0);
        assert_eq!(fit.shown.y, 0.0);
    }

    #[test]
    fn a_point_goes_to_the_screen_and_back() {
        let fit = Fit::new((1280, 720), area(-1920, 0, 1920, 1200)).unwrap();
        for point in [(-1920.0, 0.0), (-1500.5, 333.25), (-1.0, 1199.0)] {
            let back = fit.to_window(fit.to_screen(point.into()));
            assert!((back.x - point.0).abs() < 1e-9 && (back.y - point.1).abs() < 1e-9);
        }
    }

    #[test]
    fn the_middle_of_the_screen_is_the_middle_of_the_window() {
        let fit = Fit::new((1280, 720), area(0, 0, 1920, 1200)).unwrap();
        let middle = fit.to_window((960.0, 600.0).into());
        assert!((middle.x - 640.0).abs() < 1e-9 && (middle.y - 360.0).abs() < 1e-9);
    }
}
