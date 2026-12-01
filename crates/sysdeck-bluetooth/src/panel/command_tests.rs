//! The keys that ask BlueZ to do something, and what comes back.

use std::collections::HashSet;

use super::tests::{device, press, sent, snapshot, unopened_with};
use super::*;

#[test]
fn enter_connects_a_device_and_disconnects_one_that_is_connected() {
    let mut panel = unopened_with(snapshot(
        true,
        false,
        vec![device("A", false, false), device("B", true, true)],
    ));
    press(&mut panel, KeyCode::Enter);
    press(&mut panel, KeyCode::Char('j'));
    press(&mut panel, KeyCode::Char('c'));
    assert_eq!(
        sent(&mut panel),
        [
            Command::Connect {
                device: "/org/bluez/hci0/dev_A".into()
            },
            Command::Disconnect {
                device: "/org/bluez/hci0/dev_B".into()
            },
        ]
    );
    assert_eq!(panel.pending, 2);
}

#[test]
fn t_trusts_a_device_and_stops_trusting_one_that_is_trusted() {
    let mut panel = unopened_with(snapshot(
        true,
        false,
        vec![device("A", false, false), device("B", true, true)],
    ));
    press(&mut panel, KeyCode::Char('t'));
    press(&mut panel, KeyCode::Char('j'));
    press(&mut panel, KeyCode::Char('t'));
    let trust = |name: &str, on| Command::Trust {
        device: format!("/org/bluez/hci0/dev_{name}"),
        on,
    };
    assert_eq!(sent(&mut panel), [trust("A", true), trust("B", false)]);
}

#[test]
fn p_turns_the_adapter_on_or_off() {
    let mut off = unopened_with(snapshot(false, false, vec![]));
    press(&mut off, KeyCode::Char('p'));
    let mut on = unopened_with(snapshot(true, false, vec![]));
    press(&mut on, KeyCode::Char('p'));
    let power = |on| Command::Power {
        adapter: "/org/bluez/hci0".into(),
        on,
    };
    assert_eq!(sent(&mut off), [power(true)]);
    assert_eq!(sent(&mut on), [power(false)]);
}

#[test]
fn s_starts_and_stops_the_scan_but_not_with_the_adapter_off() {
    let mut idle = unopened_with(snapshot(true, false, vec![]));
    press(&mut idle, KeyCode::Char('s'));
    let mut scanning = unopened_with(snapshot(true, true, vec![]));
    press(&mut scanning, KeyCode::Char('s'));
    let scan = |on| Command::Scan {
        adapter: "/org/bluez/hci0".into(),
        on,
    };
    assert_eq!(sent(&mut idle), [scan(true)]);
    assert_eq!(sent(&mut scanning), [scan(false)]);

    let mut off = unopened_with(snapshot(false, false, vec![]));
    press(&mut off, KeyCode::Char('s'));
    assert!(sent(&mut off).is_empty());
    assert!(off.notice.is_some(), "it says why");
}

#[test]
fn forgetting_asks_first_and_only_a_y_does_it() {
    let mut panel = unopened_with(snapshot(true, false, vec![device("A", false, false)]));
    press(&mut panel, KeyCode::Char('x'));
    assert!(panel.captures_text());
    assert_eq!(panel.forgetting_name(), Some("A"));
    assert!(sent_so_far(&mut panel).is_empty());
    press(&mut panel, KeyCode::Char('y'));
    assert!(!panel.captures_text());
    assert_eq!(
        sent(&mut panel),
        [Command::Forget {
            adapter: "/org/bluez/hci0".into(),
            device: "/org/bluez/hci0/dev_A".into()
        }]
    );
}

/// What is queued so far, leaving the channel in place.
fn sent_so_far(panel: &mut BluetoothPanel) -> Vec<Command> {
    let mut receiver = panel.waiting.take().unwrap();
    let mut commands = Vec::new();
    while let Ok(command) = receiver.try_recv() {
        commands.push(command);
    }
    panel.waiting = Some(receiver);
    commands
}

#[test]
fn any_other_key_cancels_forgetting() {
    for key in [
        KeyCode::Char('n'),
        KeyCode::Esc,
        KeyCode::Enter,
        KeyCode::Char('Y'),
    ] {
        let mut panel = unopened_with(snapshot(true, false, vec![device("A", false, false)]));
        press(&mut panel, KeyCode::Char('x'));
        press(&mut panel, key);
        assert!(!panel.captures_text(), "{key:?}");
        assert!(sent(&mut panel).is_empty(), "{key:?}");
    }
}

#[test]
fn keys_from_the_sidebar_do_nothing() {
    let mut panel = unopened_with(snapshot(true, false, vec![device("A", false, false)]));
    for key in ['c', 't', 'x', 'p', 's', 'j'] {
        panel.handle_key(KeyCode::Char(key), Focus::Sidebar);
    }
    assert!(sent(&mut panel).is_empty());
    assert!(!panel.captures_text());
}

#[test]
fn a_command_that_ends_clears_the_wait_and_a_failure_is_kept() {
    let mut panel = unopened_with(snapshot(true, false, vec![device("A", false, false)]));
    press(&mut panel, KeyCode::Enter);
    assert_eq!(panel.pending, 1);
    panel.apply(Box::new(Message::Done(
        connect(),
        Err("Page timeout".into()),
    )));
    assert_eq!(panel.pending, 0);
    assert_eq!(panel.notice.as_deref(), Some("Page timeout"));
    panel.apply(Box::new(Message::Done(connect(), Ok(()))));
    assert_eq!(panel.pending, 0, "never below zero");
}

#[test]
fn the_notice_goes_with_the_next_key() {
    let mut panel = unopened_with(snapshot(true, false, vec![device("A", false, false)]));
    panel.apply(Box::new(Message::Done(connect(), Err("boom".into()))));
    press(&mut panel, KeyCode::Char('j'));
    assert_eq!(panel.notice, None);
}

#[test]
fn a_full_queue_says_so_instead_of_waiting() {
    let mut panel = unopened_with(snapshot(true, false, vec![device("A", false, false)]));
    for _ in 0..QUEUED_COMMANDS {
        press(&mut panel, KeyCode::Enter);
    }
    assert_eq!(panel.pending, QUEUED_COMMANDS);
    assert_eq!(panel.notice, None);
    press(&mut panel, KeyCode::Char('t'));
    assert_eq!(panel.pending, QUEUED_COMMANDS, "the extra one was not sent");
    assert!(panel.notice.is_some());
}

#[test]
fn the_panel_lists_its_keys_and_names_itself() {
    let panel = BluetoothPanel::new();
    assert_eq!(panel.id(), ID);
    assert!(panel.help().contains("Enter"));
    let keys: HashSet<String> = panel
        .shortcuts()
        .iter()
        .flat_map(|group| group.shortcuts.iter().map(|s| s.keys.to_string()))
        .collect();
    for key in ["j/k", "Enter/c", "t", "x", "s", "p"] {
        assert!(keys.contains(key), "{key}");
    }
}

/// Any command that finished, for the messages that say one did.
fn connect() -> Command {
    Command::Connect {
        device: "/org/bluez/hci0/dev_A".into(),
    }
}
