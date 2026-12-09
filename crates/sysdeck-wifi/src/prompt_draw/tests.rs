use crossterm::event::KeyCode;
use ratatui::{Terminal, backend::TestBackend};

use super::*;
use crate::model::Security;

fn screen(prompt: &Prompt, width: u16, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|f| draw(prompt, f, f.area())).unwrap();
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

fn prompt() -> Prompt {
    Prompt::new("cafe".into(), "/i".into(), "/ap".into(), Security::Wpa2)
}

#[test]
fn the_box_names_the_network_and_asks_for_the_password() {
    let text = screen(&prompt(), 80, 12);
    assert!(text.contains("Join cafe"));
    assert!(text.contains("Password"));
    assert!(text.contains("Enter: join"));
}

#[test]
fn what_is_typed_is_hidden_behind_one_star_per_character() {
    let mut prompt = prompt();
    for c in "secret99".chars() {
        prompt.handle_key(KeyCode::Char(c));
    }
    let text = screen(&prompt, 80, 12);
    assert!(text.contains("> ********_"));
    assert!(!text.contains("secret99"));
}

#[test]
fn a_refused_password_is_said_in_red() {
    let mut prompt = prompt();
    assert!(!screen(&prompt, 80, 12).contains("8 to 63"));
    prompt.handle_key(KeyCode::Enter);
    assert!(screen(&prompt, 80, 12).contains("8 to 63"));
}

#[test]
fn the_box_fits_a_small_area() {
    let text = screen(&prompt(), 30, 5);
    assert!(text.contains("Join"));
}

#[test]
fn the_keys_of_the_password_box_can_be_clicked() {
    let mut terminal = Terminal::new(TestBackend::new(80, 12)).unwrap();
    sysdeck_panel::click::clear();
    terminal.draw(|f| draw(&prompt(), f, f.area())).unwrap();

    let keys: Vec<Vec<KeyCode>> = sysdeck_panel::click::take()
        .into_iter()
        .map(|r| r.keys)
        .collect();
    assert!(keys.contains(&vec![KeyCode::Enter]), "{keys:?}");
    assert!(keys.contains(&vec![KeyCode::Esc]), "{keys:?}");
}
