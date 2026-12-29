use super::*;

const SIZE: (u32, u32) = (4, 3);
const STRIDE: usize = 16;

fn picture(fill: u8) -> Vec<u8> {
    vec![fill; STRIDE * 3]
}

fn pixel(buf: &[u8], x: usize, y: usize) -> u8 {
    let at = y
        .saturating_mul(STRIDE)
        .saturating_add(x.saturating_mul(BYTES_PER_PIXEL));
    buf.get(at).copied().unwrap_or(255)
}

#[test]
fn copies_only_the_rectangle() {
    let src = picture(7);
    let mut dst = picture(0);
    let rect = Rect {
        x: 1,
        y: 1,
        w: 2,
        h: 1,
    };
    assert_eq!(
        copy_rect(&src, STRIDE, &mut dst, STRIDE, SIZE, rect),
        Ok(())
    );
    assert_eq!(pixel(&dst, 1, 1), 7);
    assert_eq!(pixel(&dst, 2, 1), 7);
    assert_eq!(pixel(&dst, 0, 1), 0);
    assert_eq!(pixel(&dst, 3, 1), 0);
    assert_eq!(pixel(&dst, 1, 0), 0);
    assert_eq!(pixel(&dst, 1, 2), 0);
}

#[test]
fn a_rectangle_past_the_edge_is_cut() {
    let src = picture(9);
    let mut dst = picture(0);
    let rect = Rect {
        x: 3,
        y: 2,
        w: 50,
        h: 50,
    };
    assert_eq!(
        copy_rect(&src, STRIDE, &mut dst, STRIDE, SIZE, rect),
        Ok(())
    );
    assert_eq!(pixel(&dst, 3, 2), 9);
    assert_eq!(pixel(&dst, 2, 2), 0);
}

#[test]
fn a_rectangle_outside_copies_nothing() {
    let src = picture(9);
    let mut dst = picture(0);
    let rect = Rect {
        x: 100,
        y: 100,
        w: 5,
        h: 5,
    };
    assert_eq!(
        copy_rect(&src, STRIDE, &mut dst, STRIDE, SIZE, rect),
        Ok(())
    );
    assert_eq!(dst, picture(0));
}

#[test]
fn a_buffer_too_small_is_an_error_not_a_panic() {
    let src = vec![1u8; 8];
    let mut dst = picture(0);
    let rect = Rect::full(SIZE);
    assert_eq!(
        copy_rect(&src, STRIDE, &mut dst, STRIDE, SIZE, rect),
        Err(OutOfBounds)
    );
    let mut small = vec![0u8; 8];
    let src = picture(1);
    assert_eq!(
        copy_rect(&src, STRIDE, &mut small, STRIDE, SIZE, rect),
        Err(OutOfBounds)
    );
}

#[test]
fn a_stride_that_overflows_is_an_error() {
    let src = picture(1);
    let mut dst = picture(0);
    let rect = Rect {
        x: 0,
        y: 1,
        w: 1,
        h: 1,
    };
    let result = copy_rect(&src, usize::MAX, &mut dst, STRIDE, SIZE, rect);
    assert_eq!(result, Err(OutOfBounds));
}

#[test]
fn clamping_keeps_the_rectangle_inside() {
    let rect = Rect {
        x: u32::MAX,
        y: 2,
        w: u32::MAX,
        h: u32::MAX,
    };
    let cut = rect.clamped(SIZE);
    assert_eq!((cut.x, cut.y, cut.w, cut.h), (4, 2, 0, 1));
    assert!(cut.is_empty());
}
