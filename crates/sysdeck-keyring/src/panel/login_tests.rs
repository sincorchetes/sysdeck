//! The key that lets the password of the login open the keyring.

use super::{
    tests::{open_with_two, press, sent, snapshot, with},
    *,
};
use crate::secret::Secret;

fn with_login_slot() -> KeyringPanel {
    let mut panel = open_with_two();
    panel.status = Load::Ready(Snapshot {
        login_slot: true,
        ..snapshot(Vault::Unlocked, vec![])
    });
    panel
}

#[test]
fn l_asks_for_the_password_of_the_login_when_the_keyring_does_not_open_with_it() {
    let mut panel = open_with_two();
    press(&mut panel, KeyCode::Char('l'));
    assert!(panel.captures_text());
    for c in "the login".chars() {
        press(&mut panel, KeyCode::Char(c));
    }
    press(&mut panel, KeyCode::Enter);
    assert_eq!(
        sent(&mut panel),
        [Command::SetLoginSlot(Secret::new("the login"))]
    );
}

#[test]
fn l_stops_it_when_the_keyring_does_open_with_it() {
    let mut panel = with_login_slot();
    press(&mut panel, KeyCode::Char('l'));
    assert!(!panel.captures_text());
    assert_eq!(sent(&mut panel), [Command::RemoveLoginSlot]);
}

#[test]
fn it_is_not_done_for_a_keyring_that_is_locked_or_not_there() {
    for vault in [Vault::Locked, Vault::Missing] {
        let mut panel = with(vault, vec![]);
        press(&mut panel, KeyCode::Char('l'));
        assert!(
            !panel.captures_text() && sent(&mut panel).is_empty(),
            "{vault:?}"
        );
    }
}

#[test]
fn the_box_can_be_cancelled_and_sends_nothing() {
    let mut panel = open_with_two();
    press(&mut panel, KeyCode::Char('l'));
    press(&mut panel, KeyCode::Esc);
    assert!(!panel.captures_text() && sent(&mut panel).is_empty());
}
