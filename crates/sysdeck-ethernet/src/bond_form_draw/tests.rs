use crossterm::event::KeyCode;
use ratatui::{Terminal, backend::TestBackend, buffer::Buffer};

use super::*;
use crate::model::Member;

fn form() -> BondForm {
    let member = |name: &str| Member {
        name: name.into(),
        path: format!("/nm/{name}"),
    };
    BondForm::new(
        vec![member("eth0"), member("eth1")],
        vec!["eth0".into(), "eth1".into()],
    )
}

fn render(form: &BondForm, width: u16, height: u16) -> Buffer {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|f| draw(form, f, f.area())).unwrap();
    terminal.backend().buffer().clone()
}

fn screen(form: &BondForm, width: u16, height: u16) -> String {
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

fn find(text: &str, needle: &str) -> (u16, u16) {
    for (y, row) in text.lines().enumerate() {
        if let Some(byte) = row.find(needle) {
            let x = row[..byte].chars().count();
            return (u16::try_from(x).unwrap(), u16::try_from(y).unwrap());
        }
    }
    panic!("{needle:?} is not on the screen");
}

fn press(form: &mut BondForm, keys: &[KeyCode]) {
    for key in keys {
        form.handle_key(*key);
    }
}

#[test]
fn the_box_is_titled_and_shows_the_name_the_mode_and_every_interface() {
    let text = screen(&form(), 80, 16);
    assert!(text.contains("New bond"));
    assert!(
        text.contains("bond0_"),
        "the name, with the place of the typing"
    );
    assert!(text.contains("\u{2039} active-backup \u{203a}"));
    for member in ["[ ] eth0", "[ ] eth1"] {
        assert!(text.contains(member), "{member}");
    }
}

#[test]
fn a_chosen_interface_is_marked() {
    let mut form = form();
    press(&mut form, &[KeyCode::Tab, KeyCode::Tab, KeyCode::Char(' ')]);
    let text = screen(&form, 80, 16);
    assert!(text.contains("[x] eth0") && text.contains("[ ] eth1"));
}

#[test]
fn the_row_with_the_focus_is_marked_and_in_the_accent_color() {
    let mut form = form();
    press(&mut form, &[KeyCode::Tab]);
    let buffer = render(&form, 80, 16);
    let text = screen(&form, 80, 16);
    let row = text.lines().find(|l| l.contains("Mode")).unwrap();
    assert!(row.contains('\u{25b8}'));
    let (x, y) = find(&text, "active-backup");
    assert_eq!(buffer[(x, y)].fg, palette::accent());
}

#[test]
fn a_refusal_is_told_in_red_and_the_question_in_yellow() {
    let mut form = form();
    press(&mut form, &[KeyCode::Enter]);
    let buffer = render(&form, 80, 16);
    let text = screen(&form, 80, 16);
    let (x, y) = find(&text, "Choose at least one");
    assert_eq!(buffer[(x, y)].fg, palette::bad());

    press(
        &mut form,
        &[
            KeyCode::Tab,
            KeyCode::Tab,
            KeyCode::Char(' '),
            KeyCode::Enter,
        ],
    );
    let buffer = render(&form, 80, 16);
    let text = screen(&form, 80, 16);
    let (x, y) = find(&text, "Make bond0");
    assert_eq!(buffer[(x, y)].fg, palette::warn());
}

#[test]
fn every_refusal_has_its_own_sentence() {
    for (refusal, part) in [
        (Refusal::BadName, "letters"),
        (Refusal::NameTaken, "already"),
        (Refusal::BadMode, "mode"),
        (Refusal::NoMembers, "at least one"),
        (Refusal::TooManyMembers, "Too many"),
    ] {
        assert!(refusal_text(refusal).contains(part), "{refusal:?}");
    }
}

#[test]
fn the_box_fits_a_small_area() {
    assert!(screen(&form(), 40, 6).contains("New bond"));
}

#[test]
fn a_click_on_a_row_of_the_bond_moves_there_and_changes_the_mode_or_a_member() {
    let mut terminal = Terminal::new(TestBackend::new(100, 20)).unwrap();
    click::clear();
    terminal.draw(|f| draw(&form(), f, f.area())).unwrap();

    let keys: Vec<Vec<KeyCode>> = click::take().into_iter().map(|r| r.keys).collect();

    // The name is chosen; then the mode, and the two members.
    assert_eq!(
        keys,
        [
            vec![],
            vec![KeyCode::Down, KeyCode::Right],
            vec![KeyCode::Down, KeyCode::Down, KeyCode::Char(' ')],
            vec![
                KeyCode::Down,
                KeyCode::Down,
                KeyCode::Down,
                KeyCode::Char(' ')
            ],
        ]
        .into_iter()
        .filter(|k: &Vec<KeyCode>| !k.is_empty())
        .collect::<Vec<_>>()
    );
}

#[test]
fn nothing_in_the_bond_is_clicked_while_it_asks_a_question() {
    let mut form = form();
    form.confirming = true;
    let mut terminal = Terminal::new(TestBackend::new(100, 20)).unwrap();
    click::clear();
    terminal.draw(|f| draw(&form, f, f.area())).unwrap();

    assert!(click::take().is_empty());
}
