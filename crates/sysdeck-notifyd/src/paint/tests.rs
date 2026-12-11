use crate::look::{self, Look};

use super::*;

fn notice(app: &str, summary: &str, body: &str, level: Option<u8>) -> Notice {
    Notice {
        app: app.to_owned(),
        summary: summary.to_owned(),
        body: body.to_owned(),
        urgency: Urgency::Normal,
        lasts: None,
        level,
        passing: false,
        clickable: false,
    }
}

fn painted(sheets: &mut [Sheet]) -> (Vec<u8>, Vec<(u32, u32)>) {
    let mut writer = Writer::new();
    let mut pixels = vec![0u8; (WIDTH * height(sheets) * 4) as usize];
    let spans = draw(&mut writer, &mut pixels, look::of(None), sheets);
    (pixels, spans)
}

fn pixel(pixels: &[u8], x: u32, y: u32) -> [u8; 4] {
    let start = ((y * WIDTH + x) * 4) as usize;
    pixels[start..start + 4].try_into().unwrap()
}

/// As the shared memory has it: blue first.
fn bytes(color: Color) -> [u8; 4] {
    [color.b(), color.g(), color.r(), 0xff]
}

#[test]
fn a_box_grows_with_what_it_says() {
    let mut writer = Writer::new();
    let look = look::of(None);
    let mut tall = |n: Notice| Sheet::new(&mut writer, look, &n).height();
    let summary = tall(notice("", "Hello", "", None));
    // One line of 14 points and the border and padding around it.
    assert_eq!(summary, 20 + 28);
    assert!(tall(notice("mail", "Hello", "", None)) > summary);
    assert_eq!(tall(notice("", "Hello", "", Some(40))), summary + 16);
    let long = "words ".repeat(200);
    // Four lines of 13 points, 18.2 each.
    assert_eq!(tall(notice("", "", &long, None)), 73 + 28);
}

#[test]
fn boxes_go_one_under_another_with_clear_space_between() {
    let mut writer = Writer::new();
    let look = look::of(None);
    let mut sheets = [
        Sheet::new(&mut writer, look, &notice("", "one", "", None)),
        Sheet::new(&mut writer, look, &notice("", "two", "", None)),
    ];
    let (pixels, spans) = painted(&mut sheets);
    assert_eq!(spans, [(0, 48), (56, 104)]);
    assert_eq!(pixel(&pixels, 180, 0), bytes(look.accent));
    assert_eq!(pixel(&pixels, 180, 4), bytes(look.surface));
    assert_eq!(pixel(&pixels, 180, 52), [0, 0, 0, 0]);
    assert_eq!(pixel(&pixels, 0, 0), [0, 0, 0, 0], "a round corner");
    assert_eq!(at(&spans, 0.0), Some(0));
    assert_eq!(at(&spans, 47.9), Some(0));
    assert_eq!(at(&spans, 50.0), None);
    assert_eq!(at(&spans, 56.0), Some(1));
    assert_eq!(at(&spans, 104.0), None);
}

#[test]
fn an_urgent_one_has_the_edge_of_trouble() {
    let mut writer = Writer::new();
    let look = look::of(None);
    let mut urgent = notice("", "battery", "", None);
    urgent.urgency = Urgency::Critical;
    let mut sheets = [Sheet::new(&mut writer, look, &urgent)];
    let (pixels, _) = painted(&mut sheets);
    assert_eq!(pixel(&pixels, 180, 0), bytes(look.bad));
}

#[test]
fn the_border_is_two_wide_all_round() {
    let mut writer = Writer::new();
    let look = look::of(None);
    let mut sheets = [Sheet::new(&mut writer, look, &notice("", "x", "", None))];
    let (pixels, _) = painted(&mut sheets);
    let (edge, inside) = (bytes(look.accent), bytes(look.surface));
    for (x, y) in [(180, 1), (180, 46), (1, 24), (WIDTH - 2, 24)] {
        assert_eq!(pixel(&pixels, x, y), edge, "{x} {y}");
    }
    for (x, y) in [(180, 2), (180, 45), (2, 24), (WIDTH - 3, 24)] {
        assert_eq!(pixel(&pixels, x, y), inside, "{x} {y}");
    }
    // The inner corner follows the outer one.
    assert_eq!(pixel(&pixels, 3, 4), edge);
    assert_eq!(pixel(&pixels, 4, 4), inside);
}

/// The first and last column and row with ink inside the border.
fn ink(pixels: &[u8], rows: u32, look: Look) -> (u32, u32, u32, u32) {
    let plain = [bytes(look.surface), bytes(look.accent), [0; 4]];
    let mut found = (WIDTH, 0, rows, 0);
    for y in 0..rows {
        for x in 0..WIDTH {
            if !plain.contains(&pixel(pixels, x, y)) && x > 4 && x < WIDTH - 5 {
                let (l, r, t, b) = found;
                found = (l.min(x), r.max(x), t.min(y), b.max(y));
            }
        }
    }
    found
}

#[test]
fn the_words_start_inside_the_padding_one_under_another() {
    let mut writer = Writer::new();
    let look = look::of(None);
    let mut one = [Sheet::new(&mut writer, look, &notice("", "HHH", "", None))];
    let (pixels, spans) = painted(&mut one);
    let (left, _, top, bottom) = ink(&pixels, spans[0].1, look);
    assert!((14..=18).contains(&left), "{left}");
    assert!((15..=22).contains(&top) && bottom <= 34, "{top} {bottom}");

    let mut two = [Sheet::new(
        &mut writer,
        look,
        &notice("", "HHH", "HHH", None),
    )];
    let (pixels, spans) = painted(&mut two);
    let (.., bottom) = ink(&pixels, spans[0].1, look);
    assert!((38..=52).contains(&bottom), "{bottom}");
}

#[test]
fn the_bar_goes_from_one_padding_to_the_other() {
    let mut writer = Writer::new();
    let look = look::of(None);
    let mut sheets = [Sheet::new(&mut writer, look, &notice("", "", "", Some(50)))];
    let (pixels, _) = painted(&mut sheets);
    // 14 of border and padding, 8 of gap and half of the bar.
    let y = 26;
    assert_eq!(pixel(&pixels, 13, y), bytes(look.surface));
    assert_eq!(pixel(&pixels, 14, y), bytes(look.accent));
    assert_eq!(pixel(&pixels, 179, y), bytes(look.accent));
    assert_eq!(pixel(&pixels, 181, y), bytes(look.muted));
    assert_eq!(pixel(&pixels, 345, y), bytes(look.muted));
    assert_eq!(pixel(&pixels, 346, y), bytes(look.surface));
    assert_eq!(pixel(&pixels, 100, 21), bytes(look.surface));
    assert_eq!(pixel(&pixels, 100, 22), bytes(look.accent));
    // The ends of the bar are round.
    assert_eq!(pixel(&pixels, 14, 22), bytes(look.surface));
    assert_eq!(pixel(&pixels, 345, 22), bytes(look.surface));
}

#[test]
fn there_is_a_gap_between_each_two_boxes() {
    let mut writer = Writer::new();
    let look = look::of(None);
    let mut make = || Sheet::new(&mut writer, look, &notice("", "x", "", None));
    let three = [make(), make(), make()];
    assert_eq!(height(&three), 3 * 48 + 2 * 8);
    assert_eq!(height(&three[..1]), 48);
    assert_eq!(height(&[]), 0);
}

#[test]
fn the_bar_is_filled_as_far_as_the_level() {
    let mut writer = Writer::new();
    let look = look::of(None);
    let mut sheets = [Sheet::new(&mut writer, look, &notice("", "", "", Some(50)))];
    let (pixels, spans) = painted(&mut sheets);
    // The middle row of the bar, 8 under the padding.
    let y = spans[0].0 + BORDER + PADDING + GAP + BAR / 2;
    assert_eq!(pixel(&pixels, 40, y), bytes(look.accent));
    assert_eq!(pixel(&pixels, 300, y), bytes(look.muted));
}
