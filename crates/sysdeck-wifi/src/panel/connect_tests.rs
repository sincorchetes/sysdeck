//! The keys that join and forget networks.

use super::{
    tests::{network, snapshot, unopened},
    *,
};
use crate::model::{Secret, Security};

fn with(security: Security, saved: Option<&str>, active: bool) -> WifiPanel {
    let net = Network {
        security,
        saved: saved.map(str::to_owned),
        saved_uuid: saved.map(|_| "uuid-of-cafe".to_owned()),
        ..network("cafe", 50, active)
    };
    unopened(snapshot(true, LinkState::Disconnected, vec![net]))
}

fn press(panel: &mut WifiPanel, keys: &[KeyCode]) {
    for key in keys {
        assert!(panel.handle_key(*key, Focus::Work).is_empty());
    }
}

fn typed(panel: &mut WifiPanel, text: &str) {
    for c in text.chars() {
        press(panel, &[KeyCode::Char(c)]);
    }
}

fn sent(panel: &mut WifiPanel) -> Vec<Command> {
    let mut receiver = panel.waiting.take().expect("the job has not taken them");
    std::iter::from_fn(|| receiver.try_recv().ok()).collect()
}

#[test]
fn a_saved_network_is_joined_with_its_profile_and_no_password() {
    for key in [KeyCode::Enter, KeyCode::Char('c')] {
        let mut panel = with(Security::Wpa2, Some("/p/1"), false);
        press(&mut panel, &[key]);
        assert!(panel.prompt.is_none());
        let command = Command::Connect {
            interface: "/nm/wlan0".into(),
            profile: "/p/1".into(),
        };
        assert_eq!(sent(&mut panel), [command]);
    }
}

#[test]
fn an_open_network_is_joined_at_once() {
    let mut panel = with(Security::Open, None, false);
    press(&mut panel, &[KeyCode::Enter]);
    let command = Command::Join {
        interface: "/nm/wlan0".into(),
        access_point: "/ap/cafe".into(),
        security: Security::Open,
        password: None,
        keep: false,
    };
    assert_eq!(sent(&mut panel), [command]);
}

#[test]
fn the_network_already_connected_is_left_alone() {
    let mut panel = with(Security::Wpa2, Some("/p/1"), true);
    press(&mut panel, &[KeyCode::Enter]);
    assert!(sent(&mut panel).is_empty() && panel.prompt.is_none());
}

#[test]
fn a_network_that_logs_in_opens_the_login_form_and_not_the_password_box() {
    for security in [Security::Enterprise, Security::Wpa3Enterprise] {
        let mut panel = with(security, None, false);
        press(&mut panel, &[KeyCode::Enter]);
        assert!(panel.login.is_some() && panel.prompt.is_none());
        assert!(sent(&mut panel).is_empty());
    }
}

#[test]
fn an_owe_network_is_joined_at_once_like_an_open_one() {
    let mut panel = with(Security::Owe, None, false);
    press(&mut panel, &[KeyCode::Enter]);
    let command = Command::Join {
        interface: "/nm/wlan0".into(),
        access_point: "/ap/cafe".into(),
        security: Security::Owe,
        password: None,
        keep: false,
    };
    assert_eq!(sent(&mut panel), [command]);
}

#[test]
fn a_protected_network_without_a_profile_asks_for_the_password_first() {
    for security in [Security::Wpa, Security::Wpa2, Security::Wpa3, Security::Wep] {
        let mut panel = with(security, None, false);
        press(&mut panel, &[KeyCode::Enter]);
        assert_eq!(panel.prompt.as_ref().unwrap().network, "cafe");
        assert!(panel.captures_text());
        assert!(sent(&mut panel).is_empty());
    }
}

#[test]
fn the_password_typed_is_sent_with_the_join_and_the_question_closes() {
    let mut panel = with(Security::Wpa3, None, false);
    press(&mut panel, &[KeyCode::Enter]);
    typed(&mut panel, "12345678");
    press(&mut panel, &[KeyCode::Enter]);
    assert!(panel.prompt.is_none() && !panel.captures_text());
    let command = Command::Join {
        interface: "/nm/wlan0".into(),
        access_point: "/ap/cafe".into(),
        security: Security::Wpa3,
        password: Secret::for_security(Security::Wpa2, "12345678"),
        keep: false,
    };
    assert_eq!(sent(&mut panel), [command]);
    assert_eq!(panel.pending, 1);
}

#[test]
fn a_short_password_keeps_the_question_open_and_sends_nothing() {
    let mut panel = with(Security::Wpa2, None, false);
    press(&mut panel, &[KeyCode::Enter]);
    typed(&mut panel, "short");
    press(&mut panel, &[KeyCode::Enter]);
    assert!(panel.prompt.is_some());
    assert!(sent(&mut panel).is_empty());
}

#[test]
fn while_the_password_is_typed_the_keys_are_text_and_not_commands() {
    let mut panel = with(Security::Wpa2, None, false);
    press(&mut panel, &[KeyCode::Enter]);
    typed(&mut panel, "sxpdj");
    assert_eq!(panel.prompt.as_ref().unwrap().typed_len(), 5);
    assert!(sent(&mut panel).is_empty(), "s, p and d did not act");
}

#[test]
fn escape_closes_the_question_and_sends_nothing() {
    let mut panel = with(Security::Wpa2, None, false);
    press(&mut panel, &[KeyCode::Enter, KeyCode::Esc]);
    assert!(panel.prompt.is_none() && !panel.captures_text());
    assert!(sent(&mut panel).is_empty());
}

#[test]
fn x_asks_before_forgetting_and_only_y_confirms() {
    let mut panel = with(Security::Wpa2, Some("/p/1"), false);
    press(&mut panel, &[KeyCode::Char('x')]);
    assert_eq!(panel.forgetting.as_deref(), Some("cafe"));
    assert!(panel.captures_text());
    press(&mut panel, &[KeyCode::Char('n')]);
    assert!(panel.forgetting.is_none() && !panel.captures_text());
    assert!(sent(&mut panel).is_empty());

    let mut again = with(Security::Wpa2, Some("/p/1"), false);
    press(&mut again, &[KeyCode::Char('x'), KeyCode::Char('y')]);
    let command = Command::Forget {
        profile: "/p/1".into(),
        uuid: "uuid-of-cafe".into(),
    };
    assert_eq!(sent(&mut again), [command]);
}

#[test]
fn a_profile_that_cannot_be_pinned_by_uuid_is_never_deleted() {
    let net = Network {
        saved: Some("/p/1".into()),
        saved_uuid: None,
        ..network("cafe", 50, false)
    };
    let mut panel = unopened(snapshot(true, LinkState::Disconnected, vec![net]));
    press(&mut panel, &[KeyCode::Char('x'), KeyCode::Char('y')]);
    assert!(sent(&mut panel).is_empty());
}

#[test]
fn a_network_that_is_not_saved_has_nothing_to_forget() {
    let mut panel = with(Security::Wpa2, None, false);
    press(&mut panel, &[KeyCode::Char('x')]);
    assert!(panel.forgetting.is_none());
}

#[test]
fn a_network_that_went_away_while_asking_is_not_forgotten() {
    let mut panel = with(Security::Wpa2, Some("/p/1"), false);
    press(&mut panel, &[KeyCode::Char('x')]);
    panel.status = Load::Ready(snapshot(true, LinkState::Disconnected, vec![]));
    press(&mut panel, &[KeyCode::Char('y')]);
    assert!(sent(&mut panel).is_empty());
}

#[test]
fn without_an_interface_enter_does_nothing() {
    let mut panel = unopened(Snapshot::default());
    press(&mut panel, &[KeyCode::Enter, KeyCode::Char('x')]);
    assert!(panel.prompt.is_none() && sent(&mut panel).is_empty());
}
