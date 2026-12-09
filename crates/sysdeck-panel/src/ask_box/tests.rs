use crossterm::event::KeyCode;
use ratatui::{Terminal, backend::TestBackend};

use super::*;
use crate::click;

fn screen(lines: &[&str], width: u16, height: u16) -> (String, Vec<Vec<KeyCode>>) {
    let owned: Vec<String> = lines.iter().map(|l| (*l).to_owned()).collect();
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    click::clear();
    terminal.draw(|f| ask_box(f, f.area(), 40, &owned)).unwrap();
    let keys = click::take().into_iter().map(|r| r.keys).collect();
    (terminal.backend().to_string(), keys)
}

#[test]
fn the_question_and_the_answers_are_in_the_box() {
    let (text, _) = screen(&["Restart eth0?"], 80, 14);

    assert!(text.contains("Restart eth0?"), "{text}");
    assert!(text.contains("y: yes"), "{text}");
    assert!(text.contains("n: no"), "{text}");
}

#[test]
fn both_answers_can_be_clicked() {
    let (_, keys) = screen(&["Restart eth0?"], 80, 14);

    assert_eq!(keys, [vec![KeyCode::Char('y')], vec![KeyCode::Char('n')]]);
}

#[test]
fn a_long_question_is_wrapped_and_never_pushes_the_answers_out() {
    let long = "This is a long question that has to be broken over several lines to fit the box";

    let (text, keys) = screen(&[long, "second line"], 80, 14);

    for part in ["This is a long", "second line", "y: yes"] {
        assert!(text.contains(part), "{part}:\n{text}");
    }
    assert_eq!(keys.len(), 2);
}

#[test]
fn a_word_longer_than_the_box_is_cut() {
    let word = "x".repeat(90);

    let (text, _) = screen(&[&word], 80, 14);

    assert!(text.contains(&"x".repeat(30)), "{text}");
}

#[test]
fn a_box_too_short_for_the_answers_still_draws_the_question() {
    let (text, keys) = screen(&["Restart eth0?"], 80, 3);

    assert!(text.contains("Restart eth0?"), "{text}");
    assert!(keys.is_empty());
}

#[test]
fn a_titled_box_has_its_title_on_the_border_and_the_same_answers() {
    let mut terminal = Terminal::new(TestBackend::new(80, 14)).unwrap();
    click::clear();
    terminal
        .draw(|f| ask_box_titled(f, f.area(), 40, "Trash", &["Send it?".to_owned()]))
        .unwrap();

    let text = terminal.backend().to_string();
    assert!(
        text.contains("Trash") && text.contains("Send it?"),
        "{text}"
    );
    assert_eq!(click::take().len(), 2);
}

#[test]
fn wrapping_breaks_at_spaces() {
    assert_eq!(wrap("aa bb cc", 5), ["aa bb", "cc"]);
    assert_eq!(wrap("aa bb cc", 8), ["aa bb cc"]);
}

#[test]
fn nothing_is_one_empty_line() {
    assert_eq!(wrap("", 10), [""]);
    assert_eq!(wrap("   ", 10), [""]);
}

#[test]
fn a_cut_word_continues_on_its_own_lines() {
    assert_eq!(wrap("abcdefgh", 3), ["abc", "def", "gh"]);
}
