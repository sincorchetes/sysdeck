//! Where everything is: worked out here from the sizes of the lines, apart from the painter.

use sysdeck_look::{MOCHA, Rgb};

use super::*;

const SCREEN: (u32, u32) = (900, 600);

fn words<'a>(line: &'a str, typed: usize) -> Words<'a> {
    Words {
        title: "Locked",
        user: "User: alice",
        label: "Password: ",
        typed,
        line,
        wrong: false,
    }
}

fn picture(words: &Words<'_>) -> Vec<u8> {
    let mut canvas = vec![0; (SCREEN.0 * SCREEN.1 * 4) as usize];
    let mut painter = Painter::new(MOCHA);
    painter.paint(&mut Canvas::new(&mut canvas, SCREEN.0), SCREEN.1, words);
    canvas
}

fn pixel_of(Rgb(red, green, blue): Rgb) -> [u8; 4] {
    [blue, green, red, 0xff]
}

fn at(canvas: &[u8], x: u32, y: u32) -> [u8; 4] {
    let start = ((y * SCREEN.0 + x) * 4) as usize;
    canvas[start..start + 4].try_into().unwrap()
}

/// What the box should measure, with the painter left out: the heights of its three lines.
struct Box {
    left: u32,
    top: u32,
    height: u32,
    /// The top of each line and its height.
    lines: [(u32, u32); 3],
}

fn expected(status: &str) -> Box {
    let mut writer = Writer::monospace();
    let room = (WIDTH - 2 * (SIDE + PADDING)) as f32;
    let big = writer.paragraph("x", BIG, room, 1, false).height();
    let small = writer.paragraph(status, SMALL, room, 2, false).height();
    let gap = big / 2;
    let height = big + gap + big + gap + small + TOP + SIDE + 2 * PADDING;
    let top = (SCREEN.1 - height) / 2;
    let first = top + TOP + PADDING;
    let second = first + big + gap;
    let third = second + big + gap;
    Box {
        left: (SCREEN.0 - WIDTH) / 2,
        top,
        height,
        lines: [(first, big), (second, big), (third, small)],
    }
}

#[test]
fn the_lines_of_the_box_are_where_the_sizes_say() {
    let found = expected("Type your password");
    let canvas = picture(&words("Type your password", 0));
    let (accent, base) = (pixel_of(MOCHA.accent), pixel_of(MOCHA.base));
    let middle = SCREEN.0 / 2;

    // The top line is 9 under the top of the box, two thick; the bottom one 6 over its end.
    assert_eq!(at(&canvas, middle, found.top + 8), base);
    assert_eq!(at(&canvas, middle, found.top + 9), accent);
    assert_eq!(at(&canvas, middle, found.top + 10), accent);
    assert_eq!(at(&canvas, middle, found.top + 11), base);
    assert_eq!(at(&canvas, middle, found.top + found.height - 9), base);
    assert_eq!(at(&canvas, middle, found.top + found.height - 8), accent);
    assert_eq!(at(&canvas, middle, found.top + found.height - 7), accent);
    assert_eq!(at(&canvas, middle, found.top + found.height - 6), base);
    // The left side, six in.
    let level = found.top + found.height / 2;
    assert_eq!(at(&canvas, found.left + 5, level), base);
    assert_eq!(at(&canvas, found.left + 6, level), accent);
    assert_eq!(at(&canvas, found.left + 7, level), accent);
    assert_eq!(at(&canvas, found.left + 8, level), base);
}

/// Whether a pixel is ink: neither the background nor the line of the box.
fn is_ink(pixel: [u8; 4]) -> bool {
    pixel != pixel_of(MOCHA.base) && pixel != pixel_of(MOCHA.accent)
}

#[test]
fn the_text_starts_inside_the_margin_and_each_line_is_in_its_own_band() {
    let status = "Type your password";
    let found = expected(status);
    let canvas = picture(&words(status, 3));
    let inner = found.left + SIDE..found.left + WIDTH - SIDE;
    // From the first line: the name of the box, over its top line, is drawn above that.
    let rows = found.lines[0].0..found.top + found.height - SIDE;

    let ink: Vec<(u32, u32)> = rows
        .clone()
        .flat_map(|y| inner.clone().map(move |x| (x, y)))
        .filter(|(x, y)| is_ink(at(&canvas, *x, *y)))
        .collect();
    assert!(!ink.is_empty());
    let first_column = ink.iter().map(|(x, _)| *x).min().unwrap();
    let margin = found.left + SIDE + PADDING;
    assert!(
        // A letter may lean a little over its start.
        (margin - 4..margin + 8).contains(&first_column),
        "{first_column} is not at {margin}"
    );
    for (line, (top, height)) in found.lines.iter().enumerate() {
        let inside = |y: &u32| (*top..top + height).contains(y);
        assert!(ink.iter().any(|(_, y)| inside(y)), "line {line} is empty");
    }
    // Nothing between the lines.
    let bands: Vec<_> = found
        .lines
        .iter()
        .map(|&(top, height)| top..top + height)
        .collect();
    assert!(
        ink.iter()
            .all(|(_, y)| bands.iter().any(|band| band.contains(y))),
        "ink out of its bands"
    );
}

#[test]
fn a_long_line_is_wrapped_inside_the_box_and_uses_all_its_width() {
    // Short words, so that a line ends at about every sixteen pixels: the width a line may
    // have is told by where the last of them stops.
    let long = "a ".repeat(120);
    let found = expected(&long);
    let canvas = picture(&words(&long, 0));
    let right_of_box = found.left + WIDTH - SIDE;
    let rows = found.top + TOP..found.top + found.height - SIDE;

    let furthest = rows
        .flat_map(|y| (found.left..SCREEN.0).map(move |x| (x, y)))
        .filter(|(x, y)| *x < right_of_box && is_ink(at(&canvas, *x, *y)))
        .map(|(x, _)| x)
        .max()
        .unwrap();
    assert!(furthest > found.left + WIDTH - 90, "{furthest}");
    // Nothing is drawn past where the text may go, which is a margin short of the line.
    for y in found.top + TOP..found.top + found.height - SIDE {
        for x in right_of_box - PADDING..SCREEN.0 {
            assert!(!is_ink(at(&canvas, x, y)), "ink at {x} {y}");
        }
    }
}
