use crossterm::event::KeyCode;
use ratatui::{Terminal, backend::TestBackend};

use super::*;
use crate::{
    click::Region,
    hints::{flow, parse},
};

fn render(help: &str, width: u16, height: u16) -> (String, Vec<Region>) {
    let hints = parse(help);
    let (rows, more) = flow(&hints, width, height);
    let mut term = Terminal::new(TestBackend::new(width, height)).unwrap();
    let area = Rect::new(0, 0, width, rows.len() as u16);
    click::clear();
    term.draw(|f| draw(f, area, &hints, &rows, more)).unwrap();
    (term.backend().to_string(), click::take())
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
fn a_clickable_hint_is_told_to_the_clicks_where_it_was_drawn() {
    let (_, regions) = render("a: one · j/k: move · c: three", 40, 1);

    assert_eq!(
        regions,
        [
            Region {
                area: Rect::new(1, 0, 6, 1),
                keys: vec![KeyCode::Char('a')]
            },
            Region {
                area: Rect::new(22, 0, 8, 1),
                keys: vec![KeyCode::Char('c')]
            },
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
    term.draw(|f| draw(f, Rect::new(0, 0, 30, 1), &hints, &rows, more))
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
    click::clear();
    term.draw(|f| draw(f, Rect::new(0, 0, 4, 1), &hints, &rows, more))
        .unwrap();

    assert_eq!(click::take()[0].area, Rect::new(1, 0, 3, 1));
}

#[test]
fn what_was_on_the_line_before_does_not_show_through_and_the_colors_stay() {
    use ratatui::{style::Style, widgets::Paragraph};

    let mut term = Terminal::new(TestBackend::new(20, 1)).unwrap();
    term.draw(|f| {
        let area = f.area();
        f.render_widget(
            Paragraph::new("Enter: go to it").style(Style::new().bg(palette::surface())),
            area,
        );
        line(f, area, "Enter: go to it");
    })
    .unwrap();

    let buf = term.backend().buffer();
    // The same words, one column to the right; nothing of the old ones is left in column 0.
    assert_eq!(buf[(0, 0)].symbol(), " ");
    assert_eq!(buf[(1, 0)].symbol(), "E");
    assert_eq!(buf[(0, 0)].bg, palette::surface());
    assert_eq!(buf[(18, 0)].bg, palette::surface());
}

#[test]
fn a_single_line_is_drawn_on_the_first_row_only_and_cut_with_a_sign() {
    let mut term = Terminal::new(TestBackend::new(20, 3)).unwrap();
    click::clear();
    term.draw(|f| line(f, Rect::new(0, 0, 20, 3), "a: one · b: two · c: three"))
        .unwrap();
    let out = term.backend().to_string();

    assert!(out.contains("a: one"), "{out}");
    assert!(out.contains(MORE), "{out}");
    assert_eq!(out.lines().filter(|l| l.contains("a: one")).count(), 1);
    assert_eq!(click::take().len(), 2, "a and b were drawn, c was not");
}
