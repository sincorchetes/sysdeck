use sysdeck_look::{MOCHA, Rgb};

use super::*;

const WIDTH_OF_SCREEN: u32 = 900;
const HEIGHT_OF_SCREEN: u32 = 600;

fn words(typed: usize, line: &str, wrong: bool) -> Words<'_> {
    Words {
        title: "Locked",
        user: "User: alice",
        label: "Password: ",
        typed,
        line,
        wrong,
    }
}

fn picture(painter: &mut Painter, words: &Words<'_>) -> Vec<u8> {
    let mut canvas = vec![0; (WIDTH_OF_SCREEN * HEIGHT_OF_SCREEN * 4) as usize];
    painter.paint(
        &mut Canvas::new(&mut canvas, WIDTH_OF_SCREEN),
        HEIGHT_OF_SCREEN,
        words,
    );
    canvas
}

fn pixel_of(Rgb(red, green, blue): Rgb) -> [u8; 4] {
    [blue, green, red, 0xff]
}

/// The left, right, top and bottom of what is not the background.
fn drawn(canvas: &[u8]) -> (u32, u32, u32, u32) {
    let background = pixel_of(MOCHA.base);
    let places = canvas.as_chunks::<4>().0.iter().zip(0..);
    places
        .filter(|(pixel, _)| **pixel != background)
        .map(|(_, at)| (at % WIDTH_OF_SCREEN, at / WIDTH_OF_SCREEN))
        .fold(
            (WIDTH_OF_SCREEN, 0, HEIGHT_OF_SCREEN, 0),
            |(l, r, t, b), (x, y)| (l.min(x), r.max(x), t.min(y), b.max(y)),
        )
}

fn count_of(canvas: &[u8], wanted: [u8; 4]) -> usize {
    canvas
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|pixel| **pixel == wanted)
        .count()
}

#[test]
fn the_box_is_in_the_middle_of_the_screen_and_as_wide_as_the_login_screens() {
    let mut painter = Painter::new(MOCHA);
    let (left, right, top, bottom) = drawn(&picture(&mut painter, &words(0, "Type", false)));

    assert_eq!(left, (WIDTH_OF_SCREEN - WIDTH) / 2 + 6, "{left}");
    assert_eq!(right + 1 + 6, (WIDTH_OF_SCREEN + WIDTH) / 2, "{right}");
    // Centered up and down, give or take the title that stands over the line.
    assert!(
        (top + bottom).abs_diff(HEIGHT_OF_SCREEN) < 20,
        "{top} {bottom}"
    );
}

#[test]
fn the_box_has_the_accent_for_a_line_and_the_text_inside() {
    let mut painter = Painter::new(MOCHA);
    let canvas = picture(&mut painter, &words(3, "Type", false));

    assert!(count_of(&canvas, pixel_of(MOCHA.accent)) > 1000);
    assert!(count_of(&canvas, pixel_of(MOCHA.text)) > 50);
}

#[test]
fn a_taller_line_makes_a_taller_box_and_it_stays_in_the_middle() {
    let mut painter = Painter::new(MOCHA);
    let short = drawn(&picture(&mut painter, &words(0, "a", false)));
    let long = "a long long line ".repeat(8);
    let tall = drawn(&picture(&mut painter, &words(0, &long, false)));

    assert!(tall.3 - tall.2 > short.3 - short.2, "{short:?} {tall:?}");
    assert!((tall.2 + tall.3).abs_diff(HEIGHT_OF_SCREEN) < 20);
}

#[test]
fn a_refusal_looks_different_and_long_passwords_all_look_the_same() {
    let mut painter = Painter::new(MOCHA);
    let asking = picture(&mut painter, &words(MARKS, "no", false));

    assert!(picture(&mut painter, &words(MARKS + 10, "no", false)) == asking);
    assert!(picture(&mut painter, &words(MARKS, "no", true)) != asking);
}

#[test]
fn each_character_typed_adds_a_mark() {
    let mut painter = Painter::new(MOCHA);
    let none = picture(&mut painter, &words(0, "", false));
    let some = picture(&mut painter, &words(5, "", false));

    assert!(none != some);
    assert!(count_of(&some, pixel_of(MOCHA.text)) > count_of(&none, pixel_of(MOCHA.text)));
}
