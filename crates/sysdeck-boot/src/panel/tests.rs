use ratatui::{Terminal, backend::TestBackend};

use super::*;
use crate::{
    bus::Next,
    read::{Firmware, SecureBoot},
};

fn loaded(can_entry: bool, pending: bool) -> BootPanel {
    let mut panel = BootPanel::default();
    panel.apply(Box::new(Snapshot {
        firmware: Firmware {
            uefi: true,
            secure_boot: SecureBoot::Enabled,
            loader: Some("systemd-boot".into()),
            booted: Some("a.conf".into()),
            ..Firmware::default()
        },
        next: Some(Next {
            entries: vec!["a.conf".into(), "b.conf".into()],
            entry: pending.then(|| "b.conf".into()),
            can_entry,
            can_setup: true,
            firmware_setup: false,
        }),
        failure: None,
        chosen: false,
    }));
    panel
}

fn press(panel: &mut BootPanel, code: KeyCode) -> usize {
    panel.handle_key(code, Focus::Work).len()
}

fn screen(panel: &mut BootPanel) -> String {
    let mut terminal = Terminal::new(TestBackend::new(90, 30)).unwrap();
    terminal.draw(|f| panel.draw(f, f.area())).unwrap();
    let cells = terminal.backend().buffer().content();
    cells.iter().map(|c| c.symbol()).collect()
}

#[test]
fn an_entry_is_chosen_for_next_time_only_after_a_yes() {
    let mut panel = loaded(true, false);
    press(&mut panel, KeyCode::Char('j'));
    assert_eq!(press(&mut panel, KeyCode::Enter), 0);
    assert_eq!(panel.asking, Some(Choice::Entry("b.conf".into())));
    assert!(screen(&mut panel).contains("b.conf"));
    assert_eq!(press(&mut panel, KeyCode::Char('y')), 1);
    assert_eq!(press(&mut panel, KeyCode::Enter), 0);
    assert!(panel.asking.is_none(), "one thing at a time");
}

#[test]
fn another_key_cancels_the_question() {
    let mut panel = loaded(true, false);
    press(&mut panel, KeyCode::Char('f'));
    assert_eq!(panel.asking, Some(Choice::FirmwareSetup));
    assert_eq!(press(&mut panel, KeyCode::Char('n')), 0);
    assert!(panel.asking.is_none());
}

#[test]
fn what_the_machine_does_not_take_is_said_and_not_asked() {
    let mut panel = loaded(false, false);
    press(&mut panel, KeyCode::Enter);
    assert!(panel.asking.is_none() && panel.note.is_some());
}

#[test]
fn there_is_something_to_take_back_only_when_something_was_chosen() {
    let mut panel = loaded(true, false);
    press(&mut panel, KeyCode::Char('c'));
    assert!(panel.asking.is_none());
    let mut panel = loaded(true, true);
    press(&mut panel, KeyCode::Char('c'));
    assert_eq!(panel.asking, Some(Choice::Nothing));
}

#[test]
fn the_screen_says_how_the_machine_started() {
    let shown = screen(&mut loaded(true, true));
    for part in ["UEFI", "systemd-boot", "a.conf", "b.conf"] {
        assert!(shown.contains(part), "{part} in {shown}");
    }
}

#[test]
fn a_default_that_is_gone_is_said_to_be() {
    let mut panel = loaded(true, false);
    panel.data.as_mut().unwrap().firmware.default = Some("old.conf".into());
    assert!(screen(&mut panel).contains("no longer among"));
    panel.data.as_mut().unwrap().firmware.default = Some("a.conf".into());
    assert!(!screen(&mut panel).contains("no longer among"));
}
