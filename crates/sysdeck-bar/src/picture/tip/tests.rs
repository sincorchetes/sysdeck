use sysdeck_look::{LATTE, MOCHA};

use super::*;

fn drawn(colors: sysdeck_look::Colors, title: &str, text: &str) -> ((u32, u32), Vec<u8>) {
    let mut painter = Painter::new(colors);
    let size = painter.tip_size(title, text);
    let mut pixels = vec![0xAA; (size.0 * size.1 * 4) as usize];
    painter.tip(&mut Canvas::new(&mut pixels, size.0), size, title, text);
    (size, pixels)
}

fn at(pixels: &[u8], width: u32, x: u32, y: u32) -> [u8; 3] {
    let start = ((y * width + x) * 4) as usize;
    pixels[start..start + 3].try_into().unwrap()
}

#[test]
fn a_tooltip_is_as_large_as_what_it_says_and_has_a_title_line_more() {
    let (alone, _) = drawn(MOCHA, "Chat", "");
    let (both, _) = drawn(MOCHA, "Chat", "3 unread messages");
    assert!(alone.0 > 2 * (PAD + EDGE) && alone.1 > 2 * (PAD + EDGE));
    assert!(both.1 > alone.1);
    assert!(both.0 >= alone.0);
}

#[test]
fn a_long_text_is_wrapped_and_cut_at_four_lines() {
    let (short, _) = drawn(MOCHA, "", "word");
    let (long, _) = drawn(MOCHA, "", &"word ".repeat(400));
    assert!(long.0 <= WIDEST as u32 + 2 * (PAD + EDGE));
    assert!(long.1 > short.1);
    assert!(long.1 <= short.1 * (u32::from(MOST_LINES)) + 2 * (PAD + EDGE));
}

#[test]
fn the_tooltip_wears_the_profile_so_it_follows_a_change_of_colors() {
    let (size, dark) = drawn(MOCHA, "Chat", "x");
    let (_, light) = drawn(LATTE, "Chat", "x");
    let (x, y) = (size.0 / 2, EDGE + 1);
    let rgb = |c: sysdeck_look::Rgb| [c.2, c.1, c.0];
    assert_eq!(at(&dark, size.0, x, 0), rgb(MOCHA.accent));
    assert_eq!(at(&light, size.0, x, 0), rgb(LATTE.accent));
    assert_eq!(at(&dark, size.0, size.0 - 4, y), rgb(MOCHA.base));
    assert_eq!(at(&light, size.0, size.0 - 4, y), rgb(LATTE.base));
}
