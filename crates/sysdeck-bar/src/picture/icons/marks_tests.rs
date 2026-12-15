//! The indicators in the row: where they go, and that a click finds each one.

use sysdeck_core::bar_tray::TrayPosition;
use sysdeck_indicators::{Icon as Mark, Tone};
use sysdeck_look::MOCHA;

use super::*;
use crate::picture::{HEIGHT, Said};

const WIDTH: u32 = 300;

fn mark(tone: Tone) -> Mark {
    Mark {
        glyph: '\u{f028}',
        tone,
    }
}

fn white() -> Image {
    Image {
        width: 24,
        height: 24,
        pixels: vec![255; 24 * 24 * 4],
    }
}

/// Paints a bar with `tray` icons and `marks` indicators, the tray and the indicators in the
/// places given, and says where each item of the row went.
fn laid_out(tray: usize, marks: usize, places: (TrayPosition, TrayPosition)) -> Vec<(f32, f32)> {
    let picture = white();
    let icons = vec![
        Icon {
            picture: Some(&picture),
            overlay: None,
        };
        tray
    ];
    let marks = vec![mark(Tone::Text); marks];
    let mut painter = Painter::new(MOCHA);
    (painter.position, painter.indicators_position) = places;
    let mut pixels = vec![0; (WIDTH * HEIGHT * 4) as usize];
    let said = Said {
        words: "12:00",
        icons: &icons,
        marks: &marks,
        ..Said::default()
    };
    painter.paint(&mut Canvas::new(&mut pixels, WIDTH), &[], said);
    (0..tray + marks.len())
        .map(|at| {
            let left = painter.icon_left(WIDTH, at).unwrap();
            (left, left + SLOT)
        })
        .collect()
}

#[test]
fn the_indicators_follow_the_tray_in_one_row_when_they_share_its_place() {
    let items = laid_out(2, 3, (TrayPosition::Right, TrayPosition::Right));
    assert_eq!(items.len(), 5);
    for pair in items.windows(2) {
        assert_eq!(pair[0].1, pair[1].0, "no gap, in order");
    }
}

#[test]
fn the_indicators_are_a_row_of_their_own_where_the_user_put_them() {
    let items = laid_out(2, 2, (TrayPosition::Left, TrayPosition::Right));
    assert_eq!(items[0].0, 10.0, "the tray is after the workspaces");
    assert!(
        items[2].0 > items[1].1 + SLOT,
        "the indicators are far from it"
    );
    assert!(items[3].1 < WIDTH as f32, "and inside the bar");
}

#[test]
fn with_no_tray_the_indicators_are_numbered_from_the_first() {
    let items = laid_out(0, 2, (TrayPosition::Right, TrayPosition::Right));
    assert_eq!(items.len(), 2);
    assert_eq!(items[1].0 - items[0].0, SLOT);
}

#[test]
fn a_click_on_an_indicator_finds_its_number_after_the_tray() {
    let picture = white();
    let icons = [Icon {
        picture: Some(&picture),
        overlay: None,
    }];
    let marks = [mark(Tone::Muted), mark(Tone::Accent)];
    let mut painter = Painter::new(MOCHA);
    let mut pixels = vec![0; (WIDTH * HEIGHT * 4) as usize];
    let said = Said {
        words: "12:00",
        icons: &icons,
        marks: &marks,
        ..Said::default()
    };
    painter.paint(&mut Canvas::new(&mut pixels, WIDTH), &[], said);
    for at in 0..3 {
        let left = painter.icon_left(WIDTH, at).unwrap();
        assert_eq!(painter.icon_at(WIDTH, f64::from(left) + 1.0), Some(at));
    }
}

#[test]
fn the_song_and_the_notice_keep_away_from_the_indicators_on_the_right() {
    let items = laid_out(0, 3, (TrayPosition::Right, TrayPosition::Right));
    let first = items[0].0;
    let mut painter = Painter::new(MOCHA);
    let mut pixels = vec![0; (WIDTH * HEIGHT * 4) as usize];
    let marks = [mark(Tone::Text); 3];
    let said = Said {
        words: "12:00",
        song: Some("a very long song title that wants all the room it can get"),
        marks: &marks,
        ..Said::default()
    };
    painter.paint(&mut Canvas::new(&mut pixels, WIDTH), &[], said);
    let muted = MOCHA.muted;
    let song_pixels = |x: u32| {
        (0..HEIGHT).any(|y| {
            let at = ((y * WIDTH + x) * 4) as usize;
            pixels[at..at + 3] == [muted.2, muted.1, muted.0]
        })
    };
    assert!((0..first as u32).any(song_pixels), "the song is drawn");
    let reached = (first as u32..WIDTH).any(song_pixels);
    assert!(!reached, "nothing of the song is over the indicators");
}
