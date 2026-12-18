use ratatui::{Terminal, backend::TestBackend, buffer::Buffer};
use sysdeck_panel::palette;

use super::*;
use crate::picker::Choice;

fn picker(count: usize, cursor: usize) -> Picker {
    Picker {
        op: Op::SetDefault,
        mime: "text/html".into(),
        choices: (0..count)
            .map(|n| Choice {
                id: format!("app{n}.desktop"),
                name: format!("app{n}"),
            })
            .collect(),
        cursor,
    }
}

fn drawn(picker: &Picker, area: Rect, screen: (u16, u16)) -> Buffer {
    rust_i18n::set_locale("en-US");
    let mut terminal = Terminal::new(TestBackend::new(screen.0, screen.1)).unwrap();
    terminal.draw(|f| draw(picker, f, area)).unwrap();
    terminal.backend().buffer().clone()
}

fn row_of(buffer: &Buffer, text: &str) -> Option<u16> {
    (0..buffer.area.height).find(|&y| {
        let line: String = (0..buffer.area.width)
            .map(|x| buffer[(x, y)].symbol())
            .collect();
        line.contains(text)
    })
}

#[test]
fn the_box_is_centered_in_the_area_it_is_given() {
    let area = Rect::new(3, 2, 100, 14);
    let buffer = drawn(&picker(2, 0), area, (110, 20));
    assert_eq!(buffer[(3 + 18, 2 + 5)].symbol(), "┌");
    assert_eq!(buffer[(3 + 18 + 63, 2 + 5 + 3)].symbol(), "┘");
    assert_eq!(buffer[(3 + 18 - 1, 2 + 5)].symbol(), " ");
}

#[test]
fn a_box_wider_or_taller_than_the_area_is_cut_to_it() {
    let area = Rect::new(1, 1, 20, 3);
    let buffer = drawn(&picker(9, 0), area, (30, 8));
    assert_eq!(buffer[(1, 1)].symbol(), "┌");
    assert_eq!(buffer[(20, 3)].symbol(), "┘");
}

#[test]
fn the_choice_under_the_cursor_is_highlighted_and_the_others_are_not() {
    let buffer = drawn(&picker(3, 1), Rect::new(0, 0, 80, 12), (80, 12));
    let background = |name: &str| buffer[(30, row_of(&buffer, name).unwrap())].bg;
    assert_eq!(background("app1"), palette::surface());
    assert_ne!(background("app0"), palette::surface());
    assert_ne!(background("app2"), palette::surface());
}

#[test]
fn a_long_list_scrolls_to_keep_the_cursor_in_view() {
    let area = Rect::new(0, 0, 80, 6);
    let buffer = drawn(&picker(10, 9), area, (80, 6));
    assert!(row_of(&buffer, "app9").is_some());
    assert!(row_of(&buffer, "app6").is_some());
    assert!(row_of(&buffer, "app5").is_none());
    let top = drawn(&picker(10, 0), area, (80, 6));
    assert!(row_of(&top, "app0").is_some() && row_of(&top, "app4").is_none());
}
