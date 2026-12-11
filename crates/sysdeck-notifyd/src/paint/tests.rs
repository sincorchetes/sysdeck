use sysdeck_look::{MOCHA, Rgb};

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

fn sheet(writer: &mut Writer, notice: &Notice) -> Sheet {
    Sheet::new(writer, MOCHA, notice)
}

fn painted(sheets: &mut [Sheet]) -> (Vec<u8>, Vec<(u32, u32)>) {
    let mut writer = Writer::monospace();
    let mut pixels = vec![0u8; (WIDTH * height(sheets) * 4) as usize];
    let spans = draw(&mut writer, (&mut pixels, 1), MOCHA, sheets);
    (pixels, spans)
}

fn pixel(pixels: &[u8], x: u32, y: u32) -> [u8; 4] {
    let start = ((y * WIDTH + x) * 4) as usize;
    pixels[start..start + 4].try_into().unwrap()
}

/// As the shared memory has it: blue first.
fn bytes(Rgb(red, green, blue): Rgb) -> [u8; 4] {
    [blue, green, red, 0xff]
}

#[test]
fn a_box_grows_with_what_it_says() {
    let mut writer = Writer::monospace();
    let mut tall = |n: Notice| sheet(&mut writer, &n).height();
    // A line of 14 points, and 39 of the panel and its padding.
    assert_eq!(tall(notice("", "Hello", "", None)), 20 + 39);
    // The name is on the line of the panel: it takes no room of its own.
    assert_eq!(tall(notice("mail", "Hello", "", None)), 20 + 39);
    assert_eq!(tall(notice("", "Hello", "", Some(40))), 20 + 16 + 39);
    // Four lines of 13 points, 18.2 each.
    let long = "words ".repeat(200);
    assert_eq!(tall(notice("", "", &long, None)), 73 + 39);
    assert_eq!(TEXT_WIDTH, 324);
}

#[test]
fn boxes_go_one_under_another_with_clear_space_between() {
    let mut writer = Writer::monospace();
    let mut sheets = [
        sheet(&mut writer, &notice("", "one", "", None)),
        sheet(&mut writer, &notice("", "two", "", None)),
    ];
    let (pixels, spans) = painted(&mut sheets);
    assert_eq!(spans, [(0, 59), (67, 126)]);
    assert_eq!(pixel(&pixels, 0, 0), bytes(MOCHA.base), "square");
    assert_eq!(pixel(&pixels, 180, 63), [0, 0, 0, 0]);
    assert_eq!(at(&spans, 0.0), Some(0));
    assert_eq!(at(&spans, 58.9), Some(0));
    assert_eq!(at(&spans, 62.0), None);
    assert_eq!(at(&spans, 67.0), Some(1));
    assert_eq!(at(&spans, 126.0), None);
}

#[test]
fn a_thin_line_goes_round_with_the_name_on_it() {
    let mut writer = Writer::monospace();
    let mut sheets = [sheet(&mut writer, &notice("mail", "x", "", None))];
    let (pixels, _) = painted(&mut sheets);
    let (line, fill) = (bytes(MOCHA.accent), bytes(MOCHA.base));
    for (x, y) in [
        (300, 9),
        (300, 10),
        (180, 51),
        (180, 52),
        (6, 30),
        (7, 30),
        (353, 30),
    ] {
        assert_eq!(pixel(&pixels, x, y), line, "{x} {y}");
    }
    for (x, y) in [
        (300, 8),
        (300, 11),
        (3, 30),
        (8, 30),
        (356, 30),
        (180, 55),
        (14, 9),
    ] {
        assert_eq!(pixel(&pixels, x, y), fill, "{x} {y}");
    }
    // The name is inked across where the line is open.
    let inked = (2..18).any(|y| (18..60).any(|x| pixel(&pixels, x, y) != fill));
    assert!(inked);
}

#[test]
fn an_urgent_one_has_the_line_of_trouble() {
    let mut writer = Writer::monospace();
    let mut urgent = notice("", "battery", "", None);
    urgent.urgency = Urgency::Critical;
    let mut sheets = [sheet(&mut writer, &urgent)];
    let (pixels, _) = painted(&mut sheets);
    assert_eq!(pixel(&pixels, 300, 9), bytes(MOCHA.bad));
}

#[test]
fn the_words_start_inside_the_padding() {
    let mut writer = Writer::monospace();
    let mut two = [sheet(&mut writer, &notice("", "HHH", "HHH", None))];
    let (pixels, spans) = painted(&mut two);
    let fill = bytes(MOCHA.base);
    let ink = |x, y| pixel(&pixels, x, y) != fill;
    let end = spans[0].1 - 9;
    let first = (12..300).find(|&x| (20..end).any(|y| ink(x, y)));
    assert!(first.is_some_and(|x| (18..=22).contains(&x)), "{first:?}");
    // The body is under the summary.
    assert!((43..end).any(|y| (18..80).any(|x| ink(x, y))));
}

#[test]
fn the_bar_goes_from_one_padding_to_the_other_as_far_as_the_level() {
    let mut writer = Writer::monospace();
    let mut sheets = [sheet(&mut writer, &notice("", "", "", Some(50)))];
    let (pixels, _) = painted(&mut sheets);
    let (full, empty) = (bytes(MOCHA.accent), bytes(MOCHA.surface));
    // 21 down to the content, 8 of gap and half of the bar.
    let y = 33;
    assert_eq!(pixel(&pixels, 17, y), bytes(MOCHA.base));
    assert_eq!(pixel(&pixels, 18, y), full);
    assert_eq!(pixel(&pixels, 179, y), full);
    assert_eq!(pixel(&pixels, 181, y), empty);
    assert_eq!(pixel(&pixels, 341, y), empty);
    assert_eq!(pixel(&pixels, 342, y), bytes(MOCHA.base));
    assert_eq!(pixel(&pixels, 18, 29), full, "square ends");
}

#[test]
fn there_is_a_gap_between_each_two_boxes() {
    let mut writer = Writer::monospace();
    let mut make = || sheet(&mut writer, &notice("", "x", "", None));
    let three = [make(), make(), make()];
    assert_eq!(height(&three), 3 * 59 + 2 * 8);
    assert_eq!(height(&three[..1]), 59);
    assert_eq!(height(&[]), 0);
}
