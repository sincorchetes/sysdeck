use crossterm::event::KeyCode;
use ratatui::{Terminal, backend::TestBackend};
use sysdeck_auth::{Ask, Challenge};
use tokio::sync::oneshot;

use super::*;

fn challenge(message: &str) -> Challenge {
    Challenge {
        action_id: "org.example.act".into(),
        message: message.into(),
        user: "alice".into(),
    }
}

fn render(prompt: &Prompt, width: u16, height: u16) -> String {
    let mut term = Terminal::new(TestBackend::new(width, height)).unwrap();
    term.draw(|f| draw(f, prompt)).unwrap();
    term.backend().to_string()
}

/// A prompt with a question on screen and `typed` already typed.
fn asking(message: &str, echo: bool, typed: &str) -> Prompt {
    let mut prompt = Prompt::default();
    prompt.apply(Ask::Begin(challenge(message)));
    let (reply, _answer) = oneshot::channel();
    prompt.apply(Ask::Prompt {
        text: "Secret word: ".into(),
        echo,
        reply,
    });
    for c in typed.chars() {
        prompt.handle_key(KeyCode::Char(c));
    }
    prompt
}

#[test]
fn nothing_is_drawn_without_a_request() {
    let out = render(&Prompt::default(), 60, 12);
    assert!(
        !out.contains('╭') && !out.contains("Authentication"),
        "{out}"
    );
}

#[test]
fn the_request_names_what_polkit_asked_and_who_is_authenticating() {
    let out = render(&asking("Authentication is needed", false, ""), 80, 14);
    for want in [
        "Authentication required",
        "Authentication is needed",
        "Authenticating as alice",
        "Secret word:",
        "Enter: accept",
    ] {
        assert!(out.contains(want), "{want} missing in {out}");
    }
}

#[test]
fn a_request_with_no_message_shows_the_action() {
    let out = render(&asking("", false, ""), 80, 14);
    assert!(out.contains("org.example.act"), "{out}");
}

#[test]
fn a_hidden_answer_is_shown_as_dots_and_never_as_text() {
    let out = render(&asking("m", false, "hunter2"), 80, 14);
    assert!(out.contains("Secret word: •••••••▏"), "{out}");
    assert!(!out.contains("hunter2"), "{out}");
}

#[test]
fn the_dots_count_letters_not_bytes() {
    let out = render(&asking("m", false, "ñandú"), 80, 14);
    assert!(out.contains("Secret word: •••••▏"), "{out}");
}

#[test]
fn a_visible_answer_is_shown_as_typed() {
    let out = render(&asking("m", true, "alice"), 80, 14);
    assert!(out.contains("Secret word: alice▏"), "{out}");
}

#[test]
fn before_any_question_it_says_it_is_waiting() {
    let mut prompt = Prompt::default();
    prompt.apply(Ask::Begin(challenge("m")));
    let out = render(&prompt, 80, 14);
    assert!(out.contains("Waiting for the system"), "{out}");
    assert!(!out.contains("Secret word"), "{out}");
}

#[test]
fn messages_and_the_attempts_left_are_shown() {
    let mut prompt = asking("m", false, "");
    prompt.apply(Ask::Notice {
        text: "touch the key".into(),
        error: false,
    });
    prompt.apply(Ask::Failed { attempts_left: 2 });
    prompt.apply(Ask::Notice {
        text: "locked soon".into(),
        error: true,
    });
    let out = render(&prompt, 80, 16);
    assert!(out.contains("Wrong password. Attempts left: 2"), "{out}");
    assert!(out.contains("locked soon"), "{out}");
    assert!(
        !out.contains("touch the key"),
        "a failure clears old messages: {out}"
    );
}

#[test]
fn the_prompt_is_centered() {
    let out = render(&asking("m", false, ""), 80, 24);
    let top = out
        .lines()
        .position(|l| l.contains("Authentication required"))
        .unwrap();
    let column = out.lines().nth(top).unwrap().find('╭').unwrap();
    assert!(column > 0 && column < 80 / 2, "{column}");
    assert!(top > 0 && top < 24 / 2, "{top}");
}

#[test]
fn a_tiny_terminal_does_not_panic_and_still_shows_the_start() {
    for (width, height) in [(1, 1), (4, 3), (12, 5), (30, 6)] {
        render(
            &asking("a long message that has to wrap onto lines", false, "x"),
            width,
            height,
        );
    }
    let out = render(&asking("a long message", false, ""), 30, 10);
    assert!(out.contains("a long message"), "{out}");
}

#[test]
fn wrapped_height_counts_each_line_at_least_once() {
    let lines = vec![Line::default(), Line::from("abcd"), Line::from("abcde")];
    assert_eq!(wrapped_height(&lines, 4), 1 + 1 + 2);
    assert_eq!(
        wrapped_height(&lines, 0),
        1 + 4 + 5,
        "a zero width counts as one"
    );
}

#[test]
fn centering_puts_equal_space_on_both_sides() {
    let area = centered(Rect::new(0, 0, 80, 24), 70, 10);
    assert_eq!((area.x, area.y, area.width, area.height), (5, 7, 70, 10));
    let area = centered(Rect::new(2, 3, 20, 10), 20, 10);
    assert_eq!((area.x, area.y), (2, 3));
}

#[test]
fn the_box_is_as_tall_as_its_lines_plus_the_border() {
    // The message, who, a blank, the question, a blank and the help: six lines.
    let out = render(&asking("m", false, ""), 80, 24);
    let rows: Vec<&str> = out.lines().collect();
    let top = rows.iter().position(|l| l.contains('╭')).unwrap();
    let bottom = rows.iter().position(|l| l.contains('╰')).unwrap();
    assert_eq!(bottom - top + 1, 6 + 2, "{out}");
}

#[test]
fn a_long_line_makes_the_box_taller_by_the_rows_it_wraps_to() {
    let long = "x".repeat(150); // 70 wide minus the border leaves 68 columns: three rows
    let out = render(&asking(&long, false, ""), 80, 24);
    let rows: Vec<&str> = out.lines().collect();
    let top = rows.iter().position(|l| l.contains('╭')).unwrap();
    let bottom = rows.iter().position(|l| l.contains('╰')).unwrap();
    assert_eq!(bottom - top + 1, (5 + 3) + 2, "{out}");
}
