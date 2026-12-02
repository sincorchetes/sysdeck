use ratatui::{Terminal, backend::TestBackend};

use super::*;
use crate::option_form::OptionRow;

fn digits(c: char) -> bool {
    c.is_ascii_digit()
}

fn screen(form: &OptionForm, width: u16, height: u16) -> String {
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

fn form() -> OptionForm {
    OptionForm::new(
        "Settings of lan",
        vec![
            OptionRow::toggle("Automatic", true),
            OptionRow::choice("Mode", vec!["fast".into(), "slow".into()], 1),
            OptionRow::text("Size", "", digits, 4, "default"),
        ],
    )
}

#[test]
fn the_box_shows_the_title_the_rows_with_their_values_and_the_keys() {
    let text = screen(&form(), 100, 10);
    for part in [
        "Settings of lan",
        "Automatic",
        "yes",
        "Mode",
        "slow",
        "Size",
        "default",
        "Enter: save",
    ] {
        assert!(text.contains(part), "{part}:\n{text}");
    }
}

#[test]
fn an_empty_text_says_what_it_means_until_it_is_being_typed() {
    let mut form = form();
    assert!(screen(&form, 100, 10).contains("default"));
    form.focus = 2;
    let text = screen(&form, 100, 10);
    assert!(!text.contains("default") && text.contains("_"));
}

#[test]
fn the_question_and_a_refusal_replace_the_keys() {
    let mut form = form();
    form.ask("Really save?");
    let text = screen(&form, 100, 10);
    assert!(text.contains("Really save?") && !text.contains("Enter: save"));
    form.question = None;
    form.refuse(0, "That is not right.");
    assert!(screen(&form, 100, 10).contains("That is not right."));
}

#[test]
fn control_characters_never_reach_the_screen() {
    let form = OptionForm::new(
        "a\u{1b}[31mb",
        vec![OptionRow::choice("L\u{7}", vec!["x\u{1b}y".into()], 0)],
    );
    let text = screen(&form, 100, 8);
    assert!(!text.contains('\u{1b}') && !text.contains('\u{7}'));
    assert!(text.contains("a?[31mb"));
}

#[test]
fn the_box_fits_a_small_area() {
    assert!(screen(&form(), 30, 5).contains("Settings"));
}

#[test]
fn a_secret_is_shown_as_stars_and_says_what_empty_means() {
    let rows = vec![
        OptionRow::toggle("On", true),
        OptionRow::secret("Password", 20, "unchanged"),
    ];
    let mut form = OptionForm::new("x", rows);
    assert!(screen(&form, 100, 8).contains("unchanged"));
    form.focus = 1;
    for c in "hunter2".chars() {
        form.handle_key(crossterm::event::KeyCode::Char(c));
    }
    let text = screen(&form, 100, 8);
    assert!(text.contains("*******_") && !text.contains("hunter2"));
}
