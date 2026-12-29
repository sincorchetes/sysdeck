//! The keys of the login form of an 802.1X network, through the panel.

use sysdeck_core::eap::Method;

use super::{
    tests::{network, snapshot, unopened},
    *,
};
use crate::{
    model::Security,
    nm::{Command, Target},
};

fn enterprise() -> WifiPanel {
    let net = Network {
        security: Security::Enterprise,
        ..network("corp", 60, false)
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
fn the_form_takes_every_key_while_open_and_escape_closes_it() {
    let mut panel = enterprise();
    press(&mut panel, &[KeyCode::Enter]);
    assert!(panel.captures_text());
    typed(&mut panel, "jkx");
    assert!(
        panel.login.is_some(),
        "the keys went to the form, not the list"
    );
    press(&mut panel, &[KeyCode::Esc]);
    assert!(panel.login.is_none() && !panel.captures_text());
    assert!(sent(&mut panel).is_empty());
}

#[test]
fn a_filled_form_sends_the_login_for_the_access_point_and_closes() {
    let mut panel = enterprise();
    press(&mut panel, &[KeyCode::Enter]);
    typed(&mut panel, "ana");
    press(&mut panel, &[KeyCode::Tab, KeyCode::Tab]);
    typed(&mut panel, "hunter2");
    // Past the file of an authority, left empty, to the domain.
    press(&mut panel, &[KeyCode::Tab, KeyCode::Tab]);
    typed(&mut panel, "corp.example.org");
    press(&mut panel, &[KeyCode::Enter]);
    assert!(panel.login.is_none());
    let commands = sent(&mut panel);
    let [
        Command::JoinEnterprise {
            interface,
            target,
            security,
            login,
        },
    ] = &commands[..]
    else {
        panic!("expected one join: {commands:?}");
    };
    assert_eq!(interface, "/nm/wlan0");
    assert_eq!(*target, Target::AccessPoint("/ap/corp".into()));
    assert_eq!(*security, Security::Enterprise);
    assert_eq!(
        (login.method, login.identity.as_str()),
        (Method::Peap, "ana")
    );
}

#[test]
fn an_incomplete_form_stays_open_and_sends_nothing() {
    let mut panel = enterprise();
    press(&mut panel, &[KeyCode::Enter, KeyCode::Enter]);
    assert!(panel.login.is_some());
    assert!(sent(&mut panel).is_empty());
}

#[test]
fn a_hidden_network_that_logs_in_goes_from_its_form_to_the_login() {
    let mut panel = enterprise();
    press(&mut panel, &[KeyCode::Char('a')]);
    typed(&mut panel, "secret");
    press(&mut panel, &[KeyCode::Tab]);
    press(&mut panel, &[KeyCode::Right; 5]);
    assert_eq!(
        panel.hidden.as_ref().unwrap().security,
        Security::Enterprise
    );
    press(&mut panel, &[KeyCode::Enter]);
    assert!(panel.hidden.is_none());
    typed(&mut panel, "ana");
    press(&mut panel, &[KeyCode::Tab, KeyCode::Tab]);
    typed(&mut panel, "pw");
    press(&mut panel, &[KeyCode::Tab, KeyCode::Tab]);
    typed(&mut panel, "corp.example.org");
    press(&mut panel, &[KeyCode::Enter]);
    let commands = sent(&mut panel);
    let [Command::JoinEnterprise { target, .. }] = &commands[..] else {
        panic!("expected one join: {commands:?}");
    };
    assert_eq!(*target, Target::Hidden("secret".into()));
}
