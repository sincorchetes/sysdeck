//! The keys that share the connection and use the network of a phone.

use super::tests::{adapter, device, press, sent, snapshot, unopened_with};
use super::*;

fn phone(offers: Option<bool>) -> Device {
    Device {
        network: offers,
        ..device("Phone", false, true)
    }
}

fn sharing(powered: bool, on: bool) -> BluetoothPanel {
    let mut shot = snapshot(powered, false, vec![phone(Some(false))]);
    shot.adapter = Some(Adapter {
        sharing: on,
        discoverable: false,
        ..adapter(powered, false)
    });
    unopened_with(shot)
}

#[test]
fn s_asks_before_starting_to_share_and_only_y_starts_it() {
    let mut panel = sharing(true, false);
    press(&mut panel, KeyCode::Char('S'));
    assert!(panel.sharing_question && panel.captures_text());
    assert_eq!(panel.pending, 0, "nothing before the yes");
    press(&mut panel, KeyCode::Char('y'));
    assert!(!panel.sharing_question && !panel.captures_text());
    let command = Command::Share {
        adapter: "/org/bluez/hci0".into(),
        on: true,
    };
    assert_eq!(sent(&mut panel), [command]);
}

#[test]
fn any_other_key_than_y_cancels_the_question() {
    let mut panel = sharing(true, false);
    press(&mut panel, KeyCode::Char('S'));
    press(&mut panel, KeyCode::Char('n'));
    assert!(!panel.sharing_question);
    assert!(sent(&mut panel).is_empty());
}

#[test]
fn stopping_needs_no_question() {
    let mut panel = sharing(true, true);
    press(&mut panel, KeyCode::Char('S'));
    assert!(!panel.sharing_question);
    let command = Command::Share {
        adapter: "/org/bluez/hci0".into(),
        on: false,
    };
    assert_eq!(sent(&mut panel), [command]);
}

#[test]
fn with_bluetooth_off_there_is_nothing_to_share_over() {
    let mut panel = sharing(false, false);
    press(&mut panel, KeyCode::Char('S'));
    assert!(!panel.sharing_question && sent(&mut panel).is_empty());
    assert!(
        panel
            .notice
            .as_deref()
            .unwrap()
            .contains("Turn Bluetooth on")
    );
}

#[test]
fn n_uses_the_network_of_a_device_that_offers_it_and_leaves_it_when_in_use() {
    for (state, on) in [(Some(false), true), (Some(true), false)] {
        let mut panel = unopened_with(snapshot(true, false, vec![phone(state)]));
        press(&mut panel, KeyCode::Char('n'));
        let command = Command::UseNetwork {
            device: "/org/bluez/hci0/dev_Phone".into(),
            address: "AA:BB:CC:DD:EE:FF".into(),
            name: "Phone".into(),
            on,
        };
        assert_eq!(sent(&mut panel), [command]);
    }
}

#[test]
fn a_device_that_offers_no_network_says_so() {
    let mut panel = unopened_with(snapshot(true, false, vec![phone(None)]));
    press(&mut panel, KeyCode::Char('n'));
    assert!(sent(&mut panel).is_empty());
    assert!(
        panel
            .notice
            .as_deref()
            .unwrap()
            .contains("does not offer a network")
    );
}

#[test]
fn without_devices_or_an_adapter_the_keys_ask_nothing() {
    let mut empty = unopened_with(snapshot(true, false, vec![]));
    for key in ['S', 'n'] {
        press(&mut empty, KeyCode::Char(key));
    }
    empty.sharing_question = false;
    assert!(sent(&mut empty).is_empty());
    let mut none = unopened_with(Snapshot::default());
    for key in ['S', 'n'] {
        press(&mut none, KeyCode::Char(key));
    }
    assert!(sent(&mut none).is_empty() && !none.sharing_question);
}
