use crossterm::event::KeyCode;
use ratatui::{Terminal, backend::TestBackend};

use super::*;

fn screen(form: &HiddenForm, width: u16, height: u16) -> String {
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

fn form() -> HiddenForm {
    HiddenForm::new("/i".into())
}

#[test]
fn the_box_has_the_three_fields_and_the_keys() {
    let text = screen(&form(), 80, 12);
    for word in [
        "Hidden network",
        "Name",
        "Security",
        "Password",
        "Enter: join",
    ] {
        assert!(text.contains(word), "{word} is missing:\n{text}");
    }
    assert!(text.contains("WPA2"));
}

#[test]
fn an_open_network_has_no_password_row() {
    let mut form = form();
    form.handle_key(KeyCode::Tab);
    form.handle_key(KeyCode::Right);
    form.handle_key(KeyCode::Right);
    form.handle_key(KeyCode::Right);
    form.handle_key(KeyCode::Right);
    assert!(!screen(&form, 80, 12).contains("Password"));
}

#[test]
fn the_password_is_hidden_behind_stars() {
    let mut form = form();
    form.handle_key(KeyCode::Tab);
    form.handle_key(KeyCode::Tab);
    for c in "secret99".chars() {
        form.handle_key(KeyCode::Char(c));
    }
    let text = screen(&form, 80, 12);
    assert!(text.contains("********_"));
    assert!(!text.contains("secret99"));
}

#[test]
fn a_refusal_is_said_in_place_of_the_keys() {
    let mut form = form();
    form.handle_key(KeyCode::Enter);
    let text = screen(&form, 80, 12);
    assert!(text.contains("needs a name"));
    assert!(!text.contains("Enter: join"));
}

#[test]
fn the_box_fits_a_small_area() {
    assert!(screen(&form(), 30, 5).contains("Hidden"));
}
