use crossterm::event::KeyCode;
use ratatui::{Terminal, backend::TestBackend};

use super::*;

fn screen(form: &LineForm, width: u16, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|f| draw(form, f, f.area())).unwrap();
    let buffer = terminal.backend().buffer();
    (0..height)
        .map(|y| {
            (0..width)
                .map(|x| buffer[(x, y)].symbol().to_owned())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn the_box_has_its_title_the_question_and_the_keys() {
    let form = LineForm::new("Import a VPN", "Where is the file?");
    let text = screen(&form, 100, 12);
    assert!(text.contains("Import a VPN") && text.contains("Where is the file?"));
    assert!(text.contains("Enter: accept"));
}

#[test]
fn what_is_typed_is_shown_with_the_place_of_the_typing() {
    let mut form = LineForm::new("t", "q");
    for c in "/home/me/work.conf".chars() {
        form.handle_key(KeyCode::Char(c));
    }
    assert!(screen(&form, 100, 12).contains("> /home/me/work.conf_"));
}

#[test]
fn a_long_line_shows_its_end() {
    let mut form = LineForm::new("t", "q");
    for _ in 0..200 {
        form.handle_key(KeyCode::Char('a'));
    }
    form.handle_key(KeyCode::Char('Z'));
    assert!(screen(&form, 100, 12).contains("aZ_"));
}

#[test]
fn the_box_fits_a_small_area() {
    assert!(screen(&LineForm::new("Title", "q"), 30, 5).contains("Title"));
}
