//! The sizes of a floating window: the frame around what its program draws, and what a
//! resize with the pointer asks.

use sysdeck_compositor::utils::{Logical, Size};
use sysdeck_wm_tree::Rect;

use crate::tiling::{BORDER, TITLE};

/// The smallest a window can be made with the pointer.
const SMALLEST: i32 = 64;

/// The frame a resize gives a window, and the size asked of its program: the corner moves
/// by what the pointer did, and never past what the screen holds.
pub fn resized(area: Rect, screen: Rect, right: i32, down: i32) -> (Rect, Size<i32, Logical>) {
    let limit = |length: u32| i32::try_from(length).unwrap_or(i32::MAX).max(SMALLEST);
    let inner = inside(area);
    let size: Size<i32, Logical> = (
        inner
            .w
            .saturating_add(right)
            .clamp(SMALLEST, limit(screen.width)),
        inner
            .h
            .saturating_add(down)
            .clamp(SMALLEST, limit(screen.height)),
    )
        .into();
    let (width, height) = around(size);
    (
        Rect {
            width,
            height,
            ..area
        },
        size,
    )
}

/// The area a floating window takes when its program draws this size.
pub fn around(drawn: Size<i32, Logical>) -> (u32, u32) {
    let side = |length: i32| u32::try_from(length.saturating_add(BORDER.saturating_mul(2)));
    let width = side(drawn.w).unwrap_or(0);
    let height = side(drawn.h).unwrap_or(0).saturating_add(TITLE);
    (width, height)
}

/// The size asked of the program of a floating window of this area.
pub fn inside(area: Rect) -> Size<i32, Logical> {
    let side = |length: u32| {
        let length = i32::try_from(length).unwrap_or(i32::MAX);
        length.saturating_sub(BORDER.saturating_mul(2)).max(1)
    };
    (side(area.width), side(area.height.saturating_sub(TITLE))).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_size_asked_for_an_area_gives_that_area_back() {
        let drawn = Size::from((300, 200));
        let (width, height) = around(drawn);
        let area = Rect {
            x: 0,
            y: 0,
            width,
            height,
        };
        assert_eq!(inside(area), drawn);
        assert_eq!(inside(Rect::default()), Size::from((1, 1)));
    }

    #[test]
    fn a_resize_moves_the_corner_and_is_held_between_the_smallest_and_the_screen() {
        let screen = Rect {
            x: 0,
            y: 0,
            width: 1000,
            height: 800,
        };
        let area = Rect {
            x: 100,
            y: 50,
            width: 200,
            height: 100,
        };
        let before = inside(area);
        let (frame, size) = resized(area, screen, 30, 20);
        assert_eq!((frame.x, frame.y), (100, 50));
        assert_eq!(size, Size::from((before.w + 30, before.h + 20)));
        assert_eq!(inside(frame), size);
        let (_, smallest) = resized(area, screen, -5000, -5000);
        assert_eq!(smallest, Size::from((SMALLEST, SMALLEST)));
        let (_, largest) = resized(area, screen, 5000, 5000);
        assert_eq!(largest, Size::from((1000, 800)));
    }
}
