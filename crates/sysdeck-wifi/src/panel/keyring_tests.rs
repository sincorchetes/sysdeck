//! Where a new password goes: into the keyring when the user wants that and it is open, and into
//! the profile when not.

use super::{
    tests::{network, snapshot, unopened},
    *,
};
use crate::model::{Secret, Security};

fn panel(keyring_open: bool) -> WifiPanel {
    let net = Network {
        security: Security::Wpa2,
        ..network("cafe", 50, false)
    };
    unopened(Snapshot {
        keyring_open,
        ..snapshot(true, LinkState::Disconnected, vec![net])
    })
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

fn joined(panel: &mut WifiPanel) -> Command {
    press(panel, &[KeyCode::Enter]);
    typed(panel, "12345678");
    press(panel, &[KeyCode::Enter]);
    sent(panel).pop().expect("a command")
}

fn kept(command: &Command) -> bool {
    match command {
        Command::Join { keep, .. } | Command::JoinHidden { keep, .. } => *keep,
        other => panic!("not a join: {other:?}"),
    }
}

#[test]
fn with_the_keyring_open_a_new_password_goes_to_it_by_default() {
    let mut panel = panel(true);
    assert!(kept(&joined(&mut panel)));
}

#[test]
fn k_turns_it_off_and_on_again() {
    let mut panel = panel(true);
    press(&mut panel, &[KeyCode::Char('K')]);
    assert!(!panel.keep);
    assert!(!kept(&joined(&mut panel)));
    let mut again = super::keyring_tests::panel(true);
    press(&mut again, &[KeyCode::Char('K'), KeyCode::Char('K')]);
    assert!(kept(&joined(&mut again)));
}

#[test]
fn with_no_keyring_open_the_password_stays_in_the_profile_whatever_is_chosen() {
    let mut panel = panel(false);
    assert!(panel.keep, "wanted, and not possible");
    assert!(!kept(&joined(&mut panel)));
}

#[test]
fn a_network_with_no_password_has_nothing_to_keep() {
    let net = Network {
        security: Security::Open,
        ..network("cafe", 50, false)
    };
    let mut panel = unopened(Snapshot {
        keyring_open: true,
        ..snapshot(true, LinkState::Disconnected, vec![net])
    });
    press(&mut panel, &[KeyCode::Enter]);
    let command = sent(&mut panel).pop().unwrap();
    assert!(!kept(&command));
    assert!(matches!(command, Command::Join { password: None, .. }));
}

#[test]
fn a_hidden_network_goes_the_same_way() {
    let mut panel = panel(true);
    press(&mut panel, &[KeyCode::Char('a')]);
    typed(&mut panel, "secret-net");
    press(&mut panel, &[KeyCode::Tab, KeyCode::Tab]);
    typed(&mut panel, "hunter2hunter2");
    press(&mut panel, &[KeyCode::Enter]);
    let command = sent(&mut panel).pop().unwrap();
    assert!(matches!(
        command,
        Command::JoinHidden {
            password: Some(_),
            ..
        }
    ));
    assert!(kept(&command));
}

#[test]
fn a_profile_that_exists_is_joined_as_it_is() {
    let net = Network {
        security: Security::Wpa2,
        saved: Some("/p/1".into()),
        saved_uuid: None,
        ..network("cafe", 50, false)
    };
    let mut panel = unopened(Snapshot {
        keyring_open: true,
        ..snapshot(true, LinkState::Disconnected, vec![net])
    });
    press(&mut panel, &[KeyCode::Enter]);
    assert!(matches!(sent(&mut panel)[..], [Command::Connect { .. }]));
}

#[test]
fn the_password_that_goes_with_it_is_still_the_one_typed() {
    let mut panel = panel(true);
    let Command::Join { password, .. } = joined(&mut panel) else {
        panic!("a join");
    };
    assert_eq!(password, Secret::for_security(Security::Wpa2, "12345678"));
}
