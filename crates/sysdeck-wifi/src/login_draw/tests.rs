use crossterm::event::KeyCode;
use ratatui::{Terminal, backend::TestBackend};

use super::*;
use crate::{model::Security, nm::Target};

fn screen(form: &LoginForm, width: u16, height: u16) -> String {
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

fn form() -> LoginForm {
    LoginForm::new(
        "corp".into(),
        "/i".into(),
        Target::AccessPoint("/ap".into()),
        Security::Enterprise,
    )
}

#[test]
fn the_box_shows_the_rows_of_peap_and_the_keys() {
    let text = screen(&form(), 100, 16);
    for part in [
        "Login to corp",
        "PEAP",
        "MSCHAPv2",
        "Identity",
        "Anonymous identity",
        "Password",
        "CA certificate",
        "Server domain",
        "Enter: join",
    ] {
        assert!(text.contains(part), "{part}:\n{text}");
    }
    assert!(!text.contains("Private key"));
}

#[test]
fn empty_optional_rows_say_what_they_mean() {
    let text = screen(&form(), 100, 16);
    assert!(text.contains("certificates the system trusts"));
    assert!(text.contains("(optional)"));
}

#[test]
fn a_certificate_login_shows_the_files() {
    let mut form = form();
    form.handle_key(KeyCode::BackTab);
    form.handle_key(KeyCode::BackTab);
    form.handle_key(KeyCode::Right);
    form.handle_key(KeyCode::Right);
    let text = screen(&form, 100, 16);
    for part in ["TLS", "Client certificate", "Private key", "Key password"] {
        assert!(text.contains(part), "{part}:\n{text}");
    }
    assert!(!text.contains("Anonymous"));
}

#[test]
fn passwords_are_hidden_behind_stars() {
    let mut form = form();
    for _ in 0..3 {
        form.handle_key(KeyCode::Tab);
        form.handle_key(KeyCode::Tab);
        if form.focus == crate::login::Field::Password {
            break;
        }
    }
    for c in "secret99".chars() {
        form.handle_key(KeyCode::Char(c));
    }
    let text = screen(&form, 100, 16);
    assert!(text.contains("********_"));
    assert!(!text.contains("secret99"));
}

#[test]
fn a_refusal_replaces_the_keys() {
    let mut form = form();
    form.handle_key(KeyCode::Enter);
    let text = screen(&form, 100, 16);
    assert!(text.contains("identity is needed"));
    assert!(!text.contains("Enter: join"));
}

#[test]
fn control_characters_never_reach_the_screen() {
    let mut form = form();
    form.identity = "a\u{1b}[31mb".into();
    let text = screen(&form, 100, 16);
    assert!(!text.contains('\u{1b}') && text.contains("a?[31mb"));
}

#[test]
fn a_long_path_shows_its_end_and_a_small_area_still_fits() {
    let mut form = form();
    form.ca_certificate = format!("/{}END", "d/".repeat(100));
    let text = screen(&form, 100, 16);
    assert!(text.contains("END") && text.contains('\u{2026}'));
    assert!(screen(&form, 30, 6).contains("corp"));
}
