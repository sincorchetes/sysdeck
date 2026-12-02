use crossterm::event::KeyCode;
use ratatui::{Terminal, backend::TestBackend};

use super::*;

fn screen(form: &OptionsForm, width: u16, height: u16) -> String {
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

fn form() -> OptionsForm {
    let options = [("gateway", "vpn.example.org"), ("realm", "staff")]
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect();
    OptionsForm::new("forti".into(), options)
}

#[test]
fn the_box_is_titled_with_the_vpn_and_lists_every_option() {
    let text = screen(&form(), 100, 14);
    for part in [
        "Options of forti",
        "gateway",
        "vpn.example.org",
        "realm",
        "staff",
    ] {
        assert!(text.contains(part), "{part}:\n{text}");
    }
    assert!(text.contains("s: save"));
}

#[test]
fn an_empty_list_says_how_to_add() {
    let empty = OptionsForm::new("x".into(), vec![]);
    assert!(screen(&empty, 100, 10).contains("No options"));
}

#[test]
fn the_value_being_typed_shows_a_cursor() {
    let mut form = form();
    form.handle_key(KeyCode::Enter);
    form.handle_key(KeyCode::Char('!'));
    assert!(screen(&form, 100, 14).contains("vpn.example.org!_"));
}

#[test]
fn a_new_option_shows_what_is_typed_so_far() {
    let mut form = form();
    form.handle_key(KeyCode::Char('a'));
    form.handle_key(KeyCode::Char('x'));
    assert!(screen(&form, 100, 14).contains("x_"));
}

#[test]
fn a_refusal_and_the_question_replace_the_keys() {
    let mut form = form();
    form.handle_key(KeyCode::Char('a'));
    form.handle_key(KeyCode::Enter);
    assert!(screen(&form, 100, 14).contains("letters, digits"));
    let mut form = self::form();
    form.handle_key(KeyCode::Char('s'));
    assert!(screen(&form, 100, 14).contains("y: yes"));
}

#[test]
fn control_characters_in_what_a_profile_says_never_reach_the_screen() {
    let mut form = form();
    form.options[0].1 = "a\u{1b}[31mb".into();
    let text = screen(&form, 100, 14);
    assert!(!text.contains('\u{1b}'));
    assert!(text.contains("a?[31mb"));
}

#[test]
fn the_list_scrolls_to_keep_the_cursor_in_view() {
    let many = (0..30)
        .map(|n| (format!("k{n:02}"), String::new()))
        .collect();
    let mut form = OptionsForm::new("x".into(), many);
    for _ in 0..25 {
        form.handle_key(KeyCode::Char('j'));
    }
    let text = screen(&form, 100, 10);
    assert!(text.contains("k25"));
    assert!(!text.contains("k00"));
}

#[test]
fn a_long_value_shows_its_end_where_one_types() {
    let mut form = form();
    form.options[0].1 = format!("{}END", "x".repeat(200));
    let text = screen(&form, 100, 14);
    assert!(text.contains("END") && text.contains('\u{2026}'));
}

#[test]
fn the_box_fits_a_small_area() {
    assert!(screen(&form(), 30, 6).contains("forti"));
}
