use sysdeck_look::{MOCHA, Rgb};

use super::*;

fn lines(what: &str) -> Vec<(String, Role)> {
    vec![
        ("Title".into(), Role::Title),
        (what.into(), Role::What),
        ("Authenticating as alice".into(), Role::Quiet),
        (String::new(), Role::Gap),
        ("Password: ••••▏".into(), Role::Typed),
        (String::new(), Role::Gap),
        ("Enter: accept · Esc: cancel".into(), Role::Quiet),
    ]
}

#[test]
fn the_box_is_as_tall_as_its_lines_and_framed_in_the_accent() {
    let mut writer = Writer::monospace();
    let mut sheet = Sheet::new(&mut writer, lines("short"));
    let height = sheet.height();
    // The box less its border and padding at each side.
    assert_eq!(TEXT_WIDTH, 436);
    // Title 19, what 21, user 17, gap 8, typed 21, gap 8, help 17, and 40 around.
    assert_eq!(height, 139);

    let mut pixels = vec![0u8; (WIDTH * height * 4) as usize];
    sheet.draw(&mut writer, (&mut pixels, 1), MOCHA);
    let at = |x: u32, y: u32| {
        let start = ((y * WIDTH + x) * 4) as usize;
        pixels[start..start + 3].to_vec()
    };
    let bytes = |Rgb(red, green, blue): Rgb| vec![blue, green, red];
    assert_eq!(at(0, 0), bytes(MOCHA.base), "square");
    assert_eq!(at(400, 9), bytes(MOCHA.accent));
    assert_eq!(at(400, 15), bytes(MOCHA.base));
    // The words start at the padding, from the first line to the last, and stay inside.
    let ink = |x: u32, y: u32| at(x, y) != bytes(MOCHA.base);
    let rows = |from, to| (from..to).any(|y| (20..300).any(|x| ink(x, y)));
    assert!(
        (2..18).any(|y| (20..300).any(|x| at(x, y) != bytes(MOCHA.base))),
        "title"
    );
    assert!(rows(25, 46), "what");
    assert!(rows(100, 117), "help");
    let first = (12..300).find(|&x| (25..height - 10).any(|y| ink(x, y)));
    // Around the padding of 24: where the first column of ink is depends on the font the
    // machine has, by a pixel or two.
    assert!(first.is_some_and(|x| (20..=28).contains(&x)), "{first:?}");
}

#[test]
fn a_long_line_wraps_inside_the_box() {
    let mut writer = Writer::monospace();
    let short = Sheet::new(&mut writer, lines("short")).height();
    let mut sheet = Sheet::new(&mut writer, lines(&"words ".repeat(60)));
    let tall = sheet.height();
    assert!(tall > short, "{tall} {short}");
    let mut pixels = vec![0u8; (WIDTH * tall * 4) as usize];
    sheet.draw(&mut writer, (&mut pixels, 1), MOCHA);
    let surface = vec![MOCHA.base.2, MOCHA.base.1, MOCHA.base.0];
    let at = |x: u32, y: u32| {
        let start = ((y * WIDTH + x) * 4) as usize;
        pixels[start..start + 3].to_vec()
    };
    // Wrapped to the box: nothing in the padding at the right, and words reach near it.
    let column = |x| (25..tall - 10).any(|y| at(x, y) != surface);
    assert!((WIDTH - 21..WIDTH - 9).all(|x| !column(x)));
    assert!((WIDTH - 90..WIDTH - 21).any(column));
}

#[test]
fn a_sheet_with_no_lines_is_only_a_frame() {
    let mut writer = Writer::monospace();
    let sheet = Sheet::new(&mut writer, vec![]);
    assert_eq!(sheet.height(), TOP + SIDE + 2 * PADDING);
}
