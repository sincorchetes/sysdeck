use crossterm::event::KeyCode;
use ratatui::{Terminal, backend::TestBackend, buffer::Buffer};

use super::*;

fn form(message: Option<&str>, keys: &[&str]) -> SecretForm {
    SecretForm::new(
        "work",
        message.map(str::to_owned),
        keys.iter().map(|k| (*k).to_owned()).collect(),
    )
}

fn render(form: &SecretForm, width: u16, height: u16) -> Buffer {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|f| draw(form, f, f.area())).unwrap();
    terminal.backend().buffer().clone()
}

fn screen(form: &SecretForm, width: u16, height: u16) -> String {
    let buffer = render(form, width, height);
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
fn the_box_names_what_the_secrets_are_for_and_asks_for_each_in_words() {
    let text = screen(&form(None, &["password", "cert-pass"]), 80, 12);
    assert!(text.contains("Secrets for work"));
    assert!(text.contains("Password") && text.contains("Certificate password"));
    assert!(text.contains("Enter: next"));
}

#[test]
fn what_a_plugin_says_is_shown_above_the_secrets() {
    let text = screen(&form(Some("Enter the code"), &["password"]), 80, 12);
    let message = text
        .lines()
        .position(|l| l.contains("Enter the code"))
        .unwrap();
    let field = text.lines().position(|l| l.contains("Password")).unwrap();
    assert!(message < field);
}

#[test]
fn what_is_typed_is_hidden_behind_one_star_per_character() {
    let mut form = form(None, &["password"]);
    for c in "secret99".chars() {
        form.handle_key(KeyCode::Char(c));
    }
    let text = screen(&form, 80, 12);
    assert!(text.contains("********_"));
    assert!(!text.contains("secret99"));
}

#[test]
fn only_the_secret_with_the_focus_shows_the_place_of_the_typing() {
    let mut form = form(None, &["password", "cert-pass"]);
    let text = screen(&form, 80, 12);
    assert_eq!(text.matches('_').count(), 1);
    form.handle_key(KeyCode::Tab);
    let marked = screen(&form, 80, 12);
    let row = marked
        .lines()
        .find(|l| l.contains("Certificate password"))
        .unwrap();
    assert!(row.contains('_') && row.contains('\u{25b8}'));
}

#[test]
fn a_missing_secret_is_told_in_red() {
    let mut form = form(None, &["password"]);
    form.handle_key(KeyCode::Enter);
    let buffer = render(&form, 80, 12);
    let text = screen(&form, 80, 12);
    let (y, line) = text
        .lines()
        .enumerate()
        .find(|(_, l)| l.contains("Every one"))
        .unwrap();
    let x = line.find("Every one").unwrap();
    let column = u16::try_from(line[..x].chars().count()).unwrap();
    assert_eq!(
        buffer[(column, u16::try_from(y).unwrap())].fg,
        palette::bad()
    );
}

#[test]
fn the_names_of_a_connection_are_turned_into_words_and_the_unknown_ones_kept() {
    for (key, word) in [
        ("password", "Password"),
        ("psk", "Password"),
        ("private-key", "Private key"),
        ("cert-pass", "Certificate password"),
        ("pin", "PIN"),
        ("wep-key2", "WEP key"),
        ("otp", "otp"),
    ] {
        assert_eq!(label(key), word, "{key}");
    }
}

#[test]
fn the_box_fits_a_small_area() {
    assert!(screen(&form(None, &["password"]), 30, 5).contains("work"));
}
