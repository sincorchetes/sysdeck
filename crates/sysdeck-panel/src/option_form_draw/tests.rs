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

#[test]
fn a_long_value_is_seen_whole_where_it_is_typed_and_shortened_elsewhere() {
    let url = format!(
        "https://start.example.org/{}the-end.asc",
        "folder/".repeat(12)
    );
    let text = |label: &str| {
        crate::OptionRow::text(
            label.to_owned(),
            url.clone(),
            |c| c.is_ascii_graphic(),
            300,
            "",
        )
    };
    let mut form = crate::OptionForm::new("Form", vec![text("Address"), text("Key")]);
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(80, 20)).unwrap();
    terminal.draw(|f| form.draw(f, f.area())).unwrap();
    let screen = terminal.backend().to_string();
    // The focused one, whole: its start, and its end with the cursor.
    assert!(
        screen.contains("\u{25b8} Address  https://start.example.org/"),
        "{screen}"
    );
    assert!(screen.contains(".asc_"), "{screen}");
    // The other one keeps both ends in one line.
    let key = screen.lines().find(|l| l.contains("Key")).unwrap();
    assert!(
        key.contains("https://start") && key.contains('\u{2026}'),
        "{key}"
    );
    assert!(key.contains("the-end.asc"), "{key}");

    // And moving down, it is the other way round.
    form.handle_key(crossterm::event::KeyCode::Down);
    terminal.draw(|f| form.draw(f, f.area())).unwrap();
    let screen = terminal.backend().to_string();
    let address = screen.lines().find(|l| l.contains("Address")).unwrap();
    assert!(address.contains('\u{2026}'), "{address}");
}

#[test]
fn with_more_rows_than_fit_the_cursor_and_the_keys_stay_in_view() {
    let rows = (0..20)
        .map(|n| crate::OptionRow::fixed(format!("key{n:02}"), "value"))
        .collect();
    let mut form = crate::OptionForm::new("Form", rows);
    for _ in 0..15 {
        form.handle_key(crossterm::event::KeyCode::Down);
    }
    let text = screen(&form, 80, 10);
    assert!(text.contains("key15") && !text.contains("key02"), "{text}");
    assert!(text.contains("Esc"), "{text}");
}
