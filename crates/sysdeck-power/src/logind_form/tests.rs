use crossterm::event::KeyCode;
use sysdeck_panel::{Focus, PanelView};

use super::*;
use crate::job::Message;

fn desktop() -> System {
    System {
        possible: vec![Action::Suspend],
        ..System::default()
    }
}

fn press(panel: &mut PowerPanel, codes: &[KeyCode]) {
    for code in codes {
        panel.handle_key(*code, Focus::Work);
    }
}

fn sent(panel: &mut PowerPanel) -> Vec<Command> {
    std::iter::from_fn(|| panel.waiting.as_mut()?.try_recv().ok()).collect()
}

/// Suspend after 9 minutes, and yes.
const SUSPEND_AFTER_9: [KeyCode; 5] = [
    KeyCode::Right,
    KeyCode::Down,
    KeyCode::Char('9'),
    KeyCode::Enter,
    KeyCode::Char('y'),
];

fn suspend_after_9() -> Dropin {
    Dropin {
        idle: Some((Action::Suspend, 9)),
        ..Dropin::default()
    }
}

#[test]
fn capital_i_asks_for_what_is_written_and_the_form_opens_when_it_arrives() {
    let mut panel = PowerPanel::new();

    press(&mut panel, &[KeyCode::Char('I')]);
    assert_eq!(sent(&mut panel), [Command::ReadLogind]);
    panel.apply(Box::new(Message::Logind(desktop())));

    assert!(panel.captures_text());
}

#[test]
fn what_is_typed_is_written_after_a_yes() {
    let mut panel = PowerPanel::new();
    panel.declarative = false;
    panel.open_logind_form(desktop());

    press(&mut panel, &SUSPEND_AFTER_9);

    assert_eq!(sent(&mut panel), [Command::WriteLogind(suspend_after_9())]);
}

#[test]
fn a_declarative_machine_is_only_offered_the_lines() {
    let mut panel = PowerPanel::new();
    panel.declarative = true;
    panel.open_logind_form(desktop());

    press(&mut panel, &SUSPEND_AFTER_9);

    assert!(sent(&mut panel).is_empty());
    let lines = panel.nixos().unwrap();
    assert!(
        lines.contains("services.logind.settings.Login.IdleAction = \"suspend\";"),
        "{lines}"
    );
    assert!(lines.contains("IdleActionSec = \"9min\";"), "{lines}");
}

#[test]
fn a_laptop_form_left_as_it_was_reads_back_the_same() {
    let written = Dropin {
        lid: Some(Action::Suspend),
        lid_on_mains: Some(Action::Nothing),
        idle: Some((Action::Hibernate, 20)),
    };

    let form = LogindForm::new(System {
        written,
        possible: vec![],
        laptop: true,
    });

    assert_eq!(form.read(), Ok(written));
}
