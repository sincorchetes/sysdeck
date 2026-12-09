use ratatui::{Terminal, backend::TestBackend};

use super::*;
use crate::hints::{flow, parse};

fn render(help: &str, width: u16, height: u16) -> (String, Vec<(Rect, KeyCode)>) {
    let hints = parse(help);
    let (rows, more) = flow(&hints, width, height);
    let mut term = Terminal::new(TestBackend::new(width, height)).unwrap();
    let mut hits = Vec::new();
    let area = Rect::new(0, 0, width, rows.len() as u16);
    term.draw(|f| hits = draw(f, area, &hints, &rows, more))
        .unwrap();
    (term.backend().to_string(), hits)
}

#[test]
fn every_hint_is_drawn_when_the_line_is_wider_than_the_screen() {
    let (out, _) = render("a: one · b: two · c: three · d: four", 20, 3);

    for hint in ["a: one", "b: two", "c: three", "d: four"] {
        assert!(out.contains(hint), "missing {hint:?} in\n{out}");
    }
    assert!(out.lines().count() > 1, "{out}");
}

#[test]
fn a_clickable_hint_is_reported_where_it_was_drawn() {
    let (_, hits) = render("a: one · j/k: move · c: three", 40, 1);

    assert_eq!(
        hits,
        [
            (Rect::new(1, 0, 6, 1), KeyCode::Char('a')),
            (Rect::new(22, 0, 8, 1), KeyCode::Char('c')),
        ]
    );
}

#[test]
fn what_does_not_fit_is_marked_with_a_sign() {
    let (out, _) = render("aaaaaaaa: x · bbbbbbbb: y · cccccccc: z", 24, 1);

    assert!(out.contains(MORE), "{out}");
    assert!(!out.contains("cccccccc"), "{out}");
}

#[test]
fn the_keys_that_can_be_clicked_are_in_the_accent_color() {
    let hints = parse("a: one · j/k: move");
    let (rows, more) = flow(&hints, 30, 1);
    let mut term = Terminal::new(TestBackend::new(30, 1)).unwrap();
    term.draw(|f| {
        draw(f, Rect::new(0, 0, 30, 1), &hints, &rows, more);
    })
    .unwrap();

    let buf = term.backend().buffer();
    assert_eq!(buf[(1, 0)].fg, palette::accent());
    assert_eq!(buf[(3, 0)].fg, palette::muted(), "the words are muted");
    assert_eq!(buf[(12, 0)].fg, palette::muted(), "j/k is not one key");
}

#[test]
fn drawing_outside_the_area_is_dropped() {
    let hints = parse("a: one");
    let (rows, more) = flow(&hints, 40, 1);
    let mut term = Terminal::new(TestBackend::new(4, 1)).unwrap();
    let mut hits = Vec::new();
    term.draw(|f| hits = draw(f, Rect::new(0, 0, 4, 1), &hints, &rows, more))
        .unwrap();

    assert_eq!(hits, [(Rect::new(1, 0, 3, 1), KeyCode::Char('a'))]);
}
