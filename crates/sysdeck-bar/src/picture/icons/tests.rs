use sysdeck_look::MOCHA;

use super::*;
use crate::picture::{HEIGHT, Said};

const WIDTH: u32 = 300;

fn white(side: u32) -> Image {
    Image {
        width: side,
        height: side,
        pixels: vec![255; (side * side * 4) as usize],
    }
}

#[test]
fn the_icons_are_drawn_before_the_words_and_found_by_how_far_they_are_from_the_right() {
    let (one, two) = (white(24), white(24));
    let icon = |picture| Icon {
        picture,
        overlay: None,
    };
    let icons = [icon(Some(&one)), icon(None), icon(Some(&two))];
    let mut pixels = vec![0; (WIDTH * HEIGHT * 4) as usize];
    let mut canvas = Canvas::new(&mut pixels, WIDTH);
    let said = Said {
        words: "12:00",
        icons: &icons,
        ..Said::default()
    };
    let mut painter = Painter::new(MOCHA);
    painter.paint(&mut canvas, &[], said);
    let hits: Vec<Option<usize>> = (0..WIDTH).map(|d| painter.icon_at(f64::from(d))).collect();
    assert_eq!(hits[0], None, "the words are not an icon");
    let order: Vec<usize> = hits
        .iter()
        .flatten()
        .copied()
        .fold(Vec::new(), |mut seen, at| {
            if seen.last() != Some(&at) {
                seen.push(at);
            }
            seen
        });
    // The first icon is the farthest from the right edge.
    assert_eq!(order, [2, 1, 0]);
    assert!(pixels.chunks(4).any(|p| p[..3] == [255, 255, 255]));
}

fn colored(side: u32, bgr: [u8; 3]) -> Image {
    Image {
        width: side,
        height: side,
        pixels: [bgr[0], bgr[1], bgr[2], 255].repeat((side * side) as usize),
    }
}

#[test]
fn the_badge_of_an_icon_is_drawn_over_its_lower_right_corner_only() {
    let (main, badge) = (colored(24, [255, 0, 0]), colored(8, [0, 255, 0]));
    let icons = [Icon {
        picture: Some(&main),
        overlay: Some(&badge),
    }];
    let mut pixels = vec![0; (WIDTH * HEIGHT * 4) as usize];
    let said = Said {
        words: "12:00",
        icons: &icons,
        ..Said::default()
    };
    let mut painter = Painter::new(MOCHA);
    painter.paint(&mut Canvas::new(&mut pixels, WIDTH), &[], said);
    let over: Vec<u32> = (0..WIDTH)
        .filter(|&d| painter.icon_at(f64::from(d)) == Some(0))
        .collect();
    let from_right = (over[0] + over[over.len() - 1]) / 2;
    let middle = WIDTH - from_right;
    let pixel = |x: u32, y: u32| {
        let start = ((y * WIDTH + x) * 4) as usize;
        [pixels[start], pixels[start + 1], pixels[start + 2]]
    };
    let top = (HEIGHT - 20) / 2;
    assert_eq!(pixel(middle - 5, top + 3), [255, 0, 0], "the icon");
    assert_eq!(pixel(middle + 5, top + 15), [0, 255, 0], "the badge");
    assert_eq!(
        pixel(middle - 5, top + 15),
        [255, 0, 0],
        "the icon, away from the corner"
    );
}

#[test]
fn without_icons_nothing_is_found() {
    let mut painter = Painter::new(MOCHA);
    let mut pixels = vec![0; (WIDTH * HEIGHT * 4) as usize];
    painter.paint(&mut Canvas::new(&mut pixels, WIDTH), &[], Said::default());
    assert_eq!((0..WIDTH).find_map(|d| painter.icon_at(f64::from(d))), None);
}

/// The color of the pixel at `from_left_of_middle` pixels from the middle of the only icon and
/// `down` from the top of it, with a badge as large as `percent`.
fn with_badge_of(percent: u8, from_middle: i32, down: u32) -> [u8; 3] {
    let (main, badge) = (colored(24, [255, 0, 0]), colored(24, [0, 255, 0]));
    let icons = [Icon {
        picture: Some(&main),
        overlay: Some(&badge),
    }];
    let mut pixels = vec![0; (WIDTH * HEIGHT * 4) as usize];
    let said = Said {
        words: "12:00",
        icons: &icons,
        ..Said::default()
    };
    let mut painter = Painter::new(MOCHA);
    painter.overlay_percent = percent;
    painter.paint(&mut Canvas::new(&mut pixels, WIDTH), &[], said);
    let over: Vec<u32> = (0..WIDTH)
        .filter(|&d| painter.icon_at(f64::from(d)) == Some(0))
        .collect();
    let middle = (WIDTH - (over[0] + over[over.len() - 1]) / 2) as i32;
    let top = (HEIGHT - 20) / 2;
    let start = (((top + down) * WIDTH) as i32 + middle + from_middle) as usize * 4;
    [pixels[start], pixels[start + 1], pixels[start + 2]]
}

#[test]
fn the_size_of_the_badge_is_the_part_of_the_icon_the_user_chose() {
    // Where the icon is covered only by a badge that is large.
    let (left, high) = (-7, 4);
    assert_eq!(with_badge_of(50, left, high), [255, 0, 0]);
    assert_eq!(with_badge_of(100, left, high), [0, 255, 0]);
    // The corner is always the badge's.
    assert_eq!(with_badge_of(30, 8, 17), [0, 255, 0]);
}
