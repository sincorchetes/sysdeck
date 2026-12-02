use crossterm::event::KeyCode;
use ratatui::{Terminal, backend::TestBackend};

use super::*;

fn screen(form: &HotspotForm, width: u16, height: u16) -> String {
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

fn form() -> HotspotForm {
    HotspotForm::new("/i".into())
}

#[test]
fn the_box_has_the_four_fields_and_the_keys() {
    let text = screen(&form(), 100, 12);
    for part in [
        "Hotspot",
        "Name",
        "sysdeck",
        "Security",
        "WPA2",
        "Password",
        "Band",
        "2.4 GHz",
        "Enter: start",
    ] {
        assert!(text.contains(part), "{part}:\n{text}");
    }
}

#[test]
fn the_password_is_hidden_behind_stars() {
    let mut form = form();
    for c in "secret99".chars() {
        form.handle_key(KeyCode::Char(c));
    }
    let text = screen(&form, 100, 12);
    assert!(text.contains("********_"));
    assert!(!text.contains("secret99"));
}

#[test]
fn a_refusal_replaces_the_keys() {
    let mut form = form();
    form.handle_key(KeyCode::Enter);
    let text = screen(&form, 100, 12);
    assert!(text.contains("8 to 63") && !text.contains("Enter: start"));
}

#[test]
fn the_box_fits_a_small_area() {
    assert!(screen(&form(), 30, 5).contains("Hotspot"));
}
