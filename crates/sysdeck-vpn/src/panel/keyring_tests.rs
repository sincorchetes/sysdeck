//! Where the password of a VPN that is imported goes: to the keyring when the user wants that
//! and it is open, and asked each time when not.

use super::{
    tests::{press, sent, snapshot},
    *,
};

fn panel(keyring_open: bool) -> VpnPanel {
    let mut panel = VpnPanel::new();
    panel.status = sysdeck_panel::Load::Ready(Snapshot {
        keyring_open,
        ..snapshot(vec![])
    });
    panel
}

fn imported(panel: &mut VpnPanel) -> Command {
    press(panel, KeyCode::Char('i'));
    for c in "~/work.ovpn".chars() {
        press(panel, KeyCode::Char(c));
    }
    press(panel, KeyCode::Enter);
    sent(panel).pop().expect("a command")
}

fn kept(command: &Command) -> bool {
    match command {
        Command::Import { keep, .. } => *keep,
        other => panic!("not an import: {other:?}"),
    }
}

#[test]
fn with_the_keyring_open_the_password_of_an_imported_vpn_is_left_to_it_by_default() {
    assert!(kept(&imported(&mut panel(true))));
}

#[test]
fn k_turns_it_off_and_on_again() {
    let mut off = panel(true);
    press(&mut off, KeyCode::Char('K'));
    assert!(!off.keep);
    assert!(!kept(&imported(&mut off)));
    let mut on = panel(true);
    press(&mut on, KeyCode::Char('K'));
    press(&mut on, KeyCode::Char('K'));
    assert!(kept(&imported(&mut on)));
}

#[test]
fn with_no_keyring_open_it_is_asked_each_time_whatever_is_chosen() {
    let mut panel = panel(false);
    assert!(panel.keep, "wanted, and not possible");
    assert!(!kept(&imported(&mut panel)));
}

#[test]
fn a_command_that_is_not_an_import_is_sent_as_it_is() {
    let mut panel = panel(true);
    panel.send(Command::LoadPlugins);
    assert_eq!(sent(&mut panel), [Command::LoadPlugins]);
}
