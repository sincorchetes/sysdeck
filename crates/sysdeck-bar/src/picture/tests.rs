use sysdeck_look::{LATTE, MOCHA, Rgb};

use super::*;

const WIDTH: u32 = 300;

fn picture(buttons: &[Button<'_>], words: &str) -> Vec<u8> {
    with_song(buttons, words, None)
}

fn with_song(buttons: &[Button<'_>], words: &str, song: Option<&str>) -> Vec<u8> {
    let mut pixels = vec![0; (WIDTH * HEIGHT * 4) as usize];
    let mut canvas = Canvas::new(&mut pixels, WIDTH);
    let said = Said {
        words,
        song,
        notice: None,
        icons: &[],
    };
    Painter::new(MOCHA).paint(&mut canvas, buttons, said);
    pixels
}

/// The columns where something is not the background.
fn columns(pixels: &[u8]) -> Vec<u32> {
    let Rgb(red, green, blue) = MOCHA.base;
    let background = [blue, green, red, 0xff];
    let mut found: Vec<u32> = pixels
        .as_chunks::<4>()
        .0
        .iter()
        .zip(0..)
        .filter(|(pixel, _)| **pixel != background)
        .map(|(_, at)| at % WIDTH)
        .collect();
    found.sort_unstable();
    found.dedup();
    found
}

#[test]
fn a_click_lands_on_the_button_under_it() {
    assert_eq!(button_at(0.0, 3), Some(0));
    assert_eq!(button_at(27.9, 3), Some(0));
    assert_eq!(button_at(28.0, 3), Some(1));
    assert_eq!(button_at(83.0, 3), Some(2));
    assert_eq!(button_at(84.0, 3), None);
    assert_eq!(button_at(-1.0, 3), None);
    assert_eq!(button_at(5.0, 0), None);
}

#[test]
fn the_active_workspace_is_filled_in_its_place() {
    let buttons = [
        Button {
            name: "1",
            active: false,
        },
        Button {
            name: "2",
            active: true,
        },
    ];
    let found = columns(&picture(&buttons, ""));
    // The whole of the second, and only the figure of the first.
    assert!((28..56).all(|x| found.contains(&x)), "{found:?}");
    assert!(!found.contains(&1) && !found.contains(&60), "{found:?}");
}

#[test]
fn the_name_is_in_the_middle_of_its_button() {
    let button = |name| Button {
        name,
        active: false,
    };
    let found = columns(&picture(&[button(""), button("8")], ""));
    let (first, last) = (found.first().unwrap(), found.last().unwrap());
    // The second button goes from 28 to 56.
    assert!((first + last).abs_diff(83) <= 3, "{found:?}");
}

#[test]
fn the_bar_wears_the_colors_of_the_profile() {
    let mut pixels = vec![0; (WIDTH * HEIGHT * 4) as usize];
    let buttons = [Button {
        name: "1",
        active: true,
    }];
    let mut canvas = Canvas::new(&mut pixels, WIDTH);
    Painter::new(LATTE).paint(&mut canvas, &buttons, Said::default());
    let at = |x: usize| pixels[x * 4..x * 4 + 3].to_vec();
    let bytes = |Rgb(red, green, blue): Rgb| vec![blue, green, red];
    assert_eq!(at(1), bytes(LATTE.accent));
    assert_eq!(at(200), bytes(LATTE.base));
}

#[test]
fn what_is_playing_goes_before_the_words_and_never_over_them_or_the_buttons() {
    let button = |name| Button {
        name,
        active: false,
    };
    let buttons = [button("1"), button("2")];
    let alone = columns(&picture(&buttons, "12:00"));
    let words_start = alone.iter().copied().find(|x| *x > 100).unwrap();
    let long = "♪ A very long title indeed — Some Band";
    for song in ["♪ Song", long] {
        let both = columns(&with_song(&buttons, "12:00", Some(song)));
        let added: Vec<u32> = both.into_iter().filter(|x| !alone.contains(x)).collect();
        let (first, last) = (added.first().unwrap(), added.last().unwrap());
        // After the buttons, and a gap before the words.
        assert!(*first >= 56, "{added:?}");
        assert!(*last + 20 <= words_start, "{last} {words_start}");
    }
    // A short one is right against the words, with the gap between.
    let short = columns(&with_song(&buttons, "12:00", Some("♪ Song")));
    let last = short
        .into_iter()
        .filter(|x| !alone.contains(x))
        .max()
        .unwrap();
    assert!(
        (20..=30).contains(&(words_start - last)),
        "{last} {words_start}"
    );
    // With no room it is left out.
    let crowded = "Battery 87%    Fri 12   12:00";
    let narrow = columns(&with_song(&buttons, crowded, Some("♪ Song")));
    let words_only = columns(&picture(&buttons, crowded));
    assert_eq!(narrow, words_only);
}

/// The columns of a picture with a notice where something is of the color of what is wrong.
fn red_columns(buttons: &[Button<'_>], said: Said<'_>) -> Vec<u32> {
    let mut pixels = vec![0; (WIDTH * HEIGHT * 4) as usize];
    let mut canvas = Canvas::new(&mut pixels, WIDTH);
    Painter::new(MOCHA).paint(&mut canvas, buttons, said);
    let Rgb(red, green, blue) = MOCHA.bad;
    let mut found: Vec<u32> = pixels
        .as_chunks::<4>()
        .0
        .iter()
        .zip(0..)
        .filter(|(pixel, _)| **pixel == [blue, green, red, 0xff])
        .map(|(_, at)| at % WIDTH)
        .collect();
    found.sort_unstable();
    found.dedup();
    found
}

fn noticed<'a>(words: &'a str, song: Option<&'a str>) -> Said<'a> {
    Said {
        words,
        song,
        notice: Some("● Screen seen"),
        icons: &[],
    }
}

#[test]
fn the_notice_is_in_the_color_of_what_is_wrong_and_only_when_there_is_one() {
    let alone = Said {
        words: "12:00",
        ..Said::default()
    };
    assert!(red_columns(&[], alone).is_empty());
    assert!(!red_columns(&[], noticed("12:00", None)).is_empty());
}

#[test]
fn the_notice_is_before_the_words_with_a_gap_and_never_over_the_buttons() {
    let button = |name| Button {
        name,
        active: false,
    };
    let buttons = [button("1"), button("2")];
    let words_start = columns(&picture(&buttons, "12:00"))
        .into_iter()
        .find(|x| *x > 100)
        .unwrap();
    let found = red_columns(&buttons, noticed("12:00", None));
    let (first, last) = (found.first().unwrap(), found.last().unwrap());
    assert!(*first >= 56, "{found:?}");
    assert!(
        (20..=30).contains(&(words_start - last)),
        "{last} {words_start}"
    );
}

#[test]
fn what_is_playing_moves_before_the_notice_and_the_notice_stays_when_there_is_no_room() {
    let buttons = [Button {
        name: "1",
        active: false,
    }];
    let with_song = red_columns(&buttons, noticed("12:00", Some("♪ Song")));
    let without = red_columns(&buttons, noticed("12:00", None));
    // The notice does not move for a song.
    assert_eq!(with_song, without);
    // With the words of a machine with a battery there is little room, and it is still there.
    let crowded = red_columns(&buttons, noticed("Battery 87%    Fri 12   12:00", None));
    assert!(!crowded.is_empty());
    assert!(crowded.iter().all(|x| *x >= 28), "{crowded:?}");
}

#[test]
fn the_words_end_at_the_right() {
    let found = columns(&picture(&[], "12:00"));
    let (first, last) = (found.first().copied(), found.last().copied());
    assert!(first.is_some_and(|x| x > 200), "{found:?}");
    assert!(last.is_some_and(|x| (270..=291).contains(&x)), "{found:?}");
}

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
    let icons = [Some(&one), None, Some(&two)];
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
    assert!(!columns(&pixels).is_empty());
}

#[test]
fn without_icons_nothing_is_found() {
    let mut painter = Painter::new(MOCHA);
    let mut pixels = vec![0; (WIDTH * HEIGHT * 4) as usize];
    painter.paint(&mut Canvas::new(&mut pixels, WIDTH), &[], Said::default());
    assert_eq!((0..WIDTH).find_map(|d| painter.icon_at(f64::from(d))), None);
}
