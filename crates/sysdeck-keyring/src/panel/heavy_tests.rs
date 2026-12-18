//! The question about a file that asks more of the machine than the usual profile, and the
//! message about a KDBX 3 that does not open.

use ratatui::{Terminal, backend::TestBackend};

use super::{
    tests::{open_with_two, press, sent, type_in},
    *,
};
use crate::{import::Tried, job::Failure, secret::Secret};

fn shown(panel: &mut KeyringPanel) -> String {
    let mut terminal = Terminal::new(TestBackend::new(120, 30)).unwrap();
    terminal.draw(|f| panel.draw(f, f.area())).unwrap();
    terminal.backend().to_string()
}

fn heavy(panel: &mut KeyringPanel) {
    panel.pending = 1;
    panel.arrived(Message::Done(Err(Failure::Heavy {
        path: "/x/big.kdbx".into(),
        memory_mib: 200,
        lanes: 12,
    })));
}

#[test]
fn a_heavy_file_says_what_it_takes_and_nothing_is_read_before_the_yes() {
    let mut panel = open_with_two();
    heavy(&mut panel);
    assert!(panel.captures_text());
    assert_eq!(panel.pending, 0);
    assert_eq!(panel.notice, None, "it is a question, not a failure");
    let screen = shown(&mut panel);
    assert!(
        screen.contains("200 MiB") && screen.contains("12"),
        "{screen}"
    );
    assert!(sent(&mut panel).is_empty());
}

#[test]
fn the_answer_starts_at_no_and_enter_on_it_reads_nothing() {
    let mut panel = open_with_two();
    heavy(&mut panel);
    press(&mut panel, KeyCode::Enter);
    assert!(sent(&mut panel).is_empty());
    assert!(!panel.captures_text(), "the box is closed");
}

#[test]
fn a_yes_reads_the_file_again_with_the_question_answered() {
    let mut panel = open_with_two();
    heavy(&mut panel);
    for _ in 0..2 {
        press(&mut panel, KeyCode::Down);
    }
    press(&mut panel, KeyCode::Right);
    press(&mut panel, KeyCode::Enter);
    assert_eq!(
        sent(&mut panel),
        [Command::ReadImport {
            path: "/x/big.kdbx".into(),
            password: None,
            key_file: String::new(),
            confirmed: true,
        }]
    );
}

#[test]
fn esc_leaves_the_question_and_sends_nothing() {
    let mut panel = open_with_two();
    heavy(&mut panel);
    press(&mut panel, KeyCode::Esc);
    assert!(!panel.captures_text() && sent(&mut panel).is_empty());
}

#[test]
fn the_password_box_of_a_confirmed_file_keeps_the_confirmation() {
    let mut panel = open_with_two();
    panel.arrived(Message::Done(Err(Failure::NeedsPassword {
        path: "/x/big.kdbx".into(),
        tried: Tried::Nothing,
        confirmed: true,
    })));
    type_in(&mut panel, "pw");
    press(&mut panel, KeyCode::Enter);
    assert_eq!(
        sent(&mut panel),
        [Command::ReadImport {
            path: "/x/big.kdbx".into(),
            password: Some(Secret::new("pw")),
            key_file: String::new(),
            confirmed: true,
        }]
    );
}

#[test]
fn a_kdbx_3_that_does_not_open_says_both_causes() {
    let mut panel = open_with_two();
    panel.arrived(Message::Done(Err(Failure::NeedsPassword {
        path: "/x/old.kdbx".into(),
        tried: Tried::WrongOrDamaged,
        confirmed: false,
    })));
    let screen = shown(&mut panel);
    assert!(screen.contains("or the file is damaged"), "{screen}");
}
