//! A screen that mirrors another shows its picture scaled to fit and centered, with bars where
//! the shapes differ.

use smithay::backend::renderer::element::render_elements;
use smithay::backend::renderer::element::utils::{
    Relocate, RelocateRenderElement, RescaleRenderElement,
};
use smithay::backend::renderer::gles::GlesRenderer;
use smithay::utils::{Physical, Point};

use super::super::elements::Element;

render_elements! {
    /// What one monitor draws: its own picture, or the one of the screen it mirrors, scaled.
    /// The output manager takes a single kind of element for all the monitors.
    pub Shown<=GlesRenderer>;
    Plain=Element,
    Mirrored=Fitted,
}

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

/// The elements of a picture drawn for one screen, to be drawn on another.
pub type Fitted = RelocateRenderElement<RescaleRenderElement<Element>>;

/// Scales and moves each element: the corner of the picture is where it was, then centered.
pub fn fitted(elements: Vec<Element>, scale: f64, offset: (i32, i32)) -> Vec<Fitted> {
    let corner = Point::<i32, Physical>::from((0, 0));
    elements
        .into_iter()
        .map(|element| {
            let scaled = RescaleRenderElement::from_element(element, corner, scale);
            RelocateRenderElement::from_element(scaled, offset, Relocate::Relative)
        })
        .collect()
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
}
