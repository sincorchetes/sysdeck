use sysdeck_look::{LATTE, MOCHA};

use super::*;

fn said<'a>(title: &'a str, text: &'a str) -> Tip<'a> {
    Tip {
        picture: None,
        title,
        text,
    }
}

fn drawn(colors: sysdeck_look::Colors, tip: Tip<'_>) -> ((u32, u32), Vec<u8>) {
    let mut painter = Painter::new(colors);
    let size = painter.tip_size(tip);
    let mut pixels = vec![0xAA; (size.0 * size.1 * 4) as usize];
    painter.tip(&mut Canvas::new(&mut pixels, size.0), size, tip);
    (size, pixels)
}

fn at(pixels: &[u8], width: u32, x: u32, y: u32) -> [u8; 3] {
    let start = ((y * width + x) * 4) as usize;
    pixels[start..start + 3].try_into().unwrap()
}

fn green(side: u32) -> Image {
    Image {
        width: side,
        height: side,
        pixels: [0, 255, 0, 255].repeat((side * side) as usize),
    }
}

#[test]
fn a_tooltip_is_as_large_as_what_it_says_and_has_a_title_line_more() {
    let (alone, _) = drawn(MOCHA, said("Chat", ""));
    let (both, _) = drawn(MOCHA, said("Chat", "3 unread messages"));
    assert!(alone.0 > 2 * (PAD + EDGE) && alone.1 > 2 * (PAD + EDGE));
    assert!(both.1 > alone.1);
    assert!(both.0 >= alone.0);
}

#[test]
fn a_long_text_is_wrapped_and_cut_at_four_lines() {
    let (short, _) = drawn(MOCHA, said("", "word"));
    let (long, _) = drawn(MOCHA, said("", &"word ".repeat(400)));
    assert!(long.0 <= WIDEST as u32 + 2 * (PAD + EDGE));
    assert!(long.1 > short.1);
    assert!(long.1 <= short.1 * (u32::from(MOST_LINES)) + 2 * (PAD + EDGE));
}

#[test]
fn the_tooltip_wears_the_profile_so_it_follows_a_change_of_colors() {
    let (size, dark) = drawn(MOCHA, said("Chat", "x"));
    let (_, light) = drawn(LATTE, said("Chat", "x"));
    let (x, y) = (size.0 / 2, EDGE + 1);
    let rgb = |c: sysdeck_look::Rgb| [c.2, c.1, c.0];
    assert_eq!(at(&dark, size.0, x, 0), rgb(MOCHA.accent));
    assert_eq!(at(&light, size.0, x, 0), rgb(LATTE.accent));
    assert_eq!(at(&dark, size.0, size.0 - 4, y), rgb(MOCHA.base));
    assert_eq!(at(&light, size.0, size.0 - 4, y), rgb(LATTE.base));
}

#[test]
fn a_picture_takes_room_before_the_words_and_is_drawn_there() {
    let picture = green(32);
    let with = Tip {
        picture: Some(&picture),
        ..said("Chat", "")
    };
    let (plain, _) = drawn(MOCHA, said("Chat", ""));
    let (size, pixels) = drawn(MOCHA, with);
    assert_eq!(size.0, plain.0 + PICTURE + BESIDE);
    assert!(size.1 >= PICTURE + 2 * (PAD + EDGE));
    let middle = PAD + EDGE + PICTURE / 2;
    assert_eq!(at(&pixels, size.0, middle, middle), [0, 255, 0]);
}

#[test]
fn a_tooltip_can_be_only_a_picture() {
    let picture = green(8);
    let only = Tip {
        picture: Some(&picture),
        ..Tip::default()
    };
    let (size, _) = drawn(MOCHA, only);
    assert_eq!(
        size,
        (PICTURE + 2 * (PAD + EDGE), PICTURE + 2 * (PAD + EDGE))
    );
}
