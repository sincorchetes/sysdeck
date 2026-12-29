use super::*;

/// A picture where each pixel says where it is: `x + 16 * y` in its first byte, and 255 in the last.
fn picture(size: (u32, u32), stride_pixels: u32) -> Vec<u8> {
    let mut bytes = vec![0; (stride_pixels * size.1 * 4) as usize];
    for y in 0..size.1 {
        for x in 0..size.0 {
            let at = ((y * stride_pixels + x) * 4) as usize;
            bytes[at] = u8::try_from(x + 16 * y).unwrap();
            bytes[at + 3] = 255;
        }
    }
    bytes
}

/// What the pixel `(x, y)` of the screen must be, said the slow way.
fn expected(
    src: &[u8],
    stride: usize,
    from: (u32, u32),
    to: (u32, u32),
    x: u32,
    y: u32,
) -> [u8; 4] {
    let sx = (u64::from(x) * u64::from(from.0) / u64::from(to.0)) as usize;
    let sy = (u64::from(y) * u64::from(from.1) / u64::from(to.1)) as usize;
    let at = sy * stride + sx * 4;
    src[at..at + 4].try_into().unwrap()
}

fn whole(from: (u32, u32), to: (u32, u32)) -> (Vec<u8>, Vec<u8>) {
    let src = picture(from, from.0);
    let mut dst = vec![7; (to.0 * to.1 * 4) as usize];
    nearest(
        &src,
        (from.0 * 4) as usize,
        from,
        &mut dst,
        (to.0 * 4) as usize,
        to,
        Rect::full(to),
    )
    .unwrap();
    (src, dst)
}

const SIZES: [(u32, u32); 6] = [(8, 4), (4, 2), (3, 3), (5, 7), (16, 9), (1, 1)];

#[test]
fn every_pixel_of_the_screen_takes_the_pixel_it_lands_on() {
    for from in SIZES {
        for to in SIZES {
            let (src, dst) = whole(from, to);
            for y in 0..to.1 {
                for x in 0..to.0 {
                    let at = ((y * to.0 + x) * 4) as usize;
                    let want = expected(&src, (from.0 * 4) as usize, from, to, x, y);
                    assert_eq!(dst[at..at + 4], want, "{from:?} to {to:?} at {x},{y}");
                }
            }
        }
    }
}

#[test]
fn a_screen_of_the_size_of_the_picture_is_the_picture() {
    let (src, dst) = whole((8, 4), (8, 4));
    assert_eq!(src, dst);
}

#[test]
fn what_changed_in_the_picture_is_exactly_what_map_rect_says_in_the_screen() {
    for from in SIZES {
        for to in SIZES {
            let (mut src, mut dst) = whole(from, to);
            for (x, y, w, h) in [
                (0, 0, 1, 1),
                (1, 0, 2, 1),
                (0, 1, from.0, 1),
                (2, 1, 3, 2),
                (0, 0, from.0, from.1),
            ] {
                let rect = Rect { x, y, w, h }.clamped(from);
                if rect.is_empty() {
                    continue;
                }
                for row in rect.y..rect.y + rect.h {
                    for col in rect.x..rect.x + rect.w {
                        let at = ((row * from.0 + col) * 4) as usize;
                        src[at] = src[at].wrapping_add(101);
                    }
                }
                // Only the rectangle that map_rect says is written again.
                let area = map_rect(rect, from, to);
                nearest(
                    &src,
                    (from.0 * 4) as usize,
                    from,
                    &mut dst,
                    (to.0 * 4) as usize,
                    to,
                    area,
                )
                .unwrap();
                let mut all = vec![0; dst.len()];
                nearest(
                    &src,
                    (from.0 * 4) as usize,
                    from,
                    &mut all,
                    (to.0 * 4) as usize,
                    to,
                    Rect::full(to),
                )
                .unwrap();
                assert_eq!(dst, all, "{from:?} to {to:?} rect {rect:?} area {area:?}");
            }
        }
    }
}

#[test]
fn the_area_of_a_screen_is_no_larger_than_it_has_to_be() {
    // 8 wide on 4 wide: two pixels of the picture are one of the screen, which takes the first.
    assert_eq!(
        map_rect(
            Rect {
                x: 0,
                y: 0,
                w: 1,
                h: 1
            },
            (8, 4),
            (4, 2)
        ),
        Rect {
            x: 0,
            y: 0,
            w: 1,
            h: 1
        }
    );
    assert!(
        map_rect(
            Rect {
                x: 1,
                y: 1,
                w: 1,
                h: 1
            },
            (8, 4),
            (4, 2)
        )
        .is_empty()
    );
    // 4 wide on 8 wide: one pixel is two.
    assert_eq!(
        map_rect(
            Rect {
                x: 1,
                y: 0,
                w: 1,
                h: 1
            },
            (4, 2),
            (8, 4)
        ),
        Rect {
            x: 2,
            y: 0,
            w: 2,
            h: 2
        }
    );
    // The whole picture is the whole screen, whatever the sizes.
    for from in SIZES {
        for to in SIZES {
            assert_eq!(
                map_rect(Rect::full(from), from, to),
                Rect::full(to),
                "{from:?} {to:?}"
            );
        }
    }
    // What is outside the picture is nothing.
    assert!(
        map_rect(
            Rect {
                x: 100,
                y: 100,
                w: 5,
                h: 5
            },
            (8, 4),
            (4, 2)
        )
        .is_empty()
    );
}

#[test]
fn a_buffer_that_is_too_small_is_an_error_and_not_a_panic() {
    let src = picture((8, 4), 8);
    let mut dst = vec![0; 4 * 2 * 4];
    let full = Rect::full((4, 2));
    let run = |src: &[u8], src_stride, dst: &mut [u8], dst_stride| {
        nearest(src, src_stride, (8, 4), dst, dst_stride, (4, 2), full)
    };
    assert_eq!(run(&src, 32, &mut dst, 16), Ok(()));
    // The screen takes the rows 0 and 2 of the picture, so it is the third that is missing.
    assert_eq!(run(&src[..64], 32, &mut dst, 16), Err(OutOfBounds));
    assert_eq!(
        run(&src[..95], 32, &mut dst, 16),
        Err(OutOfBounds),
        "the row is cut"
    );
    assert_eq!(run(&src[..96], 32, &mut dst, 16), Ok(()));
    assert_eq!(run(&src, 32, &mut dst[..31], 16), Err(OutOfBounds));
    assert_eq!(run(&src, usize::MAX, &mut dst, 16), Err(OutOfBounds));
    assert_eq!(run(&src, 32, &mut dst, usize::MAX), Err(OutOfBounds));
}

#[test]
fn a_picture_or_a_rectangle_with_nothing_in_it_writes_nothing() {
    let src = picture((8, 4), 8);
    let mut dst = vec![9; 4 * 2 * 4];
    let empty = Rect {
        x: 0,
        y: 0,
        w: 0,
        h: 2,
    };
    nearest(&src, 32, (8, 4), &mut dst, 16, (4, 2), empty).unwrap();
    for from in [(0, 0), (0, 4), (8, 0)] {
        nearest(&src, 32, from, &mut dst, 16, (4, 2), Rect::full((4, 2))).unwrap();
    }
    assert!(dst.iter().all(|byte| *byte == 9));
}
