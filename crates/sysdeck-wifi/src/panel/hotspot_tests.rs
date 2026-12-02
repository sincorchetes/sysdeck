//! The keys that share the connection and check it.

use super::{
    tests::{network, snapshot, unopened},
    *,
};
use crate::model::Snapshot;

fn press(panel: &mut WifiPanel, keys: &[KeyCode]) {
    for key in keys {
        assert!(panel.handle_key(*key, Focus::Work).is_empty());
    }
}

fn sent(panel: &mut WifiPanel) -> Vec<Command> {
    let mut receiver = panel.waiting.take().expect("the job has not taken them");
    std::iter::from_fn(|| receiver.try_recv().ok()).collect()
}

fn panel(enabled: bool, hotspot: bool) -> WifiPanel {
    unopened(Snapshot {
        hotspot,
        ..snapshot(
            enabled,
            LinkState::Disconnected,
            vec![network("cafe", 50, false)],
        )
    })
}

#[test]
fn shift_h_opens_the_form_and_it_takes_every_key_while_open() {
    let mut panel = panel(true, false);
    press(&mut panel, &[KeyCode::Char('H')]);
    assert!(panel.hotspot_form.is_some() && panel.captures_text());
    press(&mut panel, &[KeyCode::Char('j')]);
    assert!(panel.hotspot_form.is_some());
    press(&mut panel, &[KeyCode::Esc]);
    assert!(panel.hotspot_form.is_none() && sent(&mut panel).is_empty());
}

#[test]
fn a_filled_form_sends_the_hotspot_and_closes() {
    let mut panel = panel(true, false);
    press(&mut panel, &[KeyCode::Char('H')]);
    for c in "hunter2hunter2".chars() {
        press(&mut panel, &[KeyCode::Char(c)]);
    }
    press(&mut panel, &[KeyCode::Enter]);
    assert!(panel.hotspot_form.is_none());
    let commands = sent(&mut panel);
    assert!(matches!(&commands[..], [Command::StartHotspot { name, .. }] if name == "sysdeck"));
}

#[test]
fn with_the_radio_off_it_says_so_and_does_not_open() {
    let mut panel = panel(false, false);
    press(&mut panel, &[KeyCode::Char('H')]);
    assert!(panel.hotspot_form.is_none() && panel.notice.is_some());
}

#[test]
fn while_sharing_the_same_key_stops_it() {
    let mut panel = panel(true, true);
    press(&mut panel, &[KeyCode::Char('H')]);
    assert!(panel.hotspot_form.is_none());
    let stop = Command::Disconnect {
        interface: "/nm/wlan0".into(),
    };
    assert_eq!(sent(&mut panel), [stop]);
}

#[test]
fn r_asks_for_a_check_of_the_internet() {
    let mut panel = panel(true, false);
    press(&mut panel, &[KeyCode::Char('r')]);
    assert_eq!(sent(&mut panel), [Command::CheckConnectivity]);
}

#[test]
fn the_keys_are_in_the_help_of_the_panel() {
    let groups = panel(true, false).shortcuts();
    let keys: Vec<&str> = groups
        .iter()
        .flat_map(|g| g.shortcuts.iter())
        .map(|s| s.keys.as_str())
        .collect();
    assert!(keys.contains(&"H") && keys.contains(&"r"));
}
