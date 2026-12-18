//! The key that edits the IPv4 settings of a saved network.

use sysdeck_core::netconf::IpConfig;

use super::{
    tests::{network, snapshot, unopened},
    *,
};

fn saved(ssid: &str, active: bool) -> Network {
    Network {
        saved: Some(format!("/p/{ssid}")),
        saved_uuid: None,
        ..network(ssid, 60, active)
    }
}

fn with_networks(networks: Vec<Network>) -> WifiPanel {
    unopened(snapshot(true, LinkState::Connected, networks))
}

fn press(panel: &mut WifiPanel, code: KeyCode) {
    assert!(panel.handle_key(code, Focus::Work).is_empty());
}

fn sent(panel: &mut WifiPanel) -> Vec<Command> {
    let mut receiver = panel.waiting.take().expect("the job has not taken them");
    std::iter::from_fn(|| receiver.try_recv().ok()).collect()
}

fn loaded(panel: &mut WifiPanel) {
    panel.apply(Box::new(Message::Loaded(Ok(IpConfig::default()))));
}

#[test]
fn e_asks_for_the_settings_of_the_profile_and_the_form_opens_when_they_arrive() {
    let mut panel = with_networks(vec![saved("home", true)]);
    press(&mut panel, KeyCode::Char('e'));
    assert!(panel.editor.is_none(), "not before they arrive");
    let command = Command::Load {
        profile: "/p/home".into(),
    };
    assert_eq!(sent(&mut panel), [command]);
    loaded(&mut panel);
    assert!(panel.editor.is_some(), "the form is open");
    assert_eq!(panel.pending, 0);
    assert!(panel.captures_text());
}

#[test]
fn a_network_without_a_profile_says_it_must_be_joined_first() {
    let mut panel = with_networks(vec![network("cafe", 60, false)]);
    press(&mut panel, KeyCode::Char('e'));
    assert!(sent(&mut panel).is_empty());
    assert!(panel.notice.as_deref().unwrap().contains("Join it first"));
}

#[test]
fn without_an_interface_or_networks_e_asks_nothing() {
    let mut empty = with_networks(vec![]);
    press(&mut empty, KeyCode::Char('e'));
    let mut none = unopened(Snapshot::default());
    press(&mut none, KeyCode::Char('e'));
    assert!(sent(&mut empty).is_empty() && sent(&mut none).is_empty());
}

#[test]
fn a_second_e_while_the_settings_are_on_their_way_asks_nothing_more() {
    let mut panel = with_networks(vec![saved("home", true)]);
    press(&mut panel, KeyCode::Char('e'));
    press(&mut panel, KeyCode::Char('e'));
    assert_eq!(sent(&mut panel).len(), 1);
}

#[test]
fn settings_that_cannot_be_read_leave_a_notice_and_no_form() {
    let mut panel = with_networks(vec![saved("home", true)]);
    press(&mut panel, KeyCode::Char('e'));
    panel.apply(Box::new(Message::Loaded(Err("denied".into()))));
    assert!(panel.editor.is_none());
    assert_eq!(panel.notice.as_deref(), Some("denied"));
    press(&mut panel, KeyCode::Char('e'));
    assert_eq!(sent(&mut panel).len(), 2, "it can be asked again");
}

#[test]
fn settings_nobody_asked_for_open_nothing() {
    let mut panel = with_networks(vec![saved("home", true)]);
    loaded(&mut panel);
    assert!(panel.editor.is_none());
}

#[test]
fn while_the_form_is_open_the_keys_are_for_it_and_not_for_the_list() {
    let mut panel = with_networks(vec![saved("home", true)]);
    press(&mut panel, KeyCode::Char('e'));
    loaded(&mut panel);
    for key in ['d', 'p', 's', 'x'] {
        press(&mut panel, KeyCode::Char(key));
    }
    assert_eq!(
        sent(&mut panel).len(),
        1,
        "only the load: nothing was disconnected"
    );
    assert!(panel.forgetting.is_none());
}

#[test]
fn escape_closes_the_form_and_sends_nothing() {
    let mut panel = with_networks(vec![saved("home", true)]);
    press(&mut panel, KeyCode::Char('e'));
    loaded(&mut panel);
    press(&mut panel, KeyCode::Esc);
    assert!(panel.editor.is_none() && !panel.captures_text());
    assert_eq!(sent(&mut panel).len(), 1, "only the load");
}

fn confirmed(panel: &mut WifiPanel) -> Vec<Command> {
    press(panel, KeyCode::Char('e'));
    loaded(panel);
    press(panel, KeyCode::Enter);
    press(panel, KeyCode::Char('y'));
    assert!(panel.editor.is_none());
    sent(panel)
}

#[test]
fn a_confirmed_form_for_the_connected_network_saves_and_applies_it_now() {
    let mut panel = with_networks(vec![saved("home", true)]);
    let commands = confirmed(&mut panel);
    let save = Command::Save {
        interface: "/nm/wlan0".into(),
        profile: "/p/home".into(),
        ip: Box::default(),
        reapply: true,
    };
    assert_eq!(commands[1], save);
    assert_eq!(panel.pending, 1);
}

#[test]
fn a_confirmed_form_for_another_network_saves_without_switching_to_it() {
    let mut panel = with_networks(vec![saved("home", true), saved("cafe", false)]);
    press(&mut panel, KeyCode::Char('j'));
    let commands = confirmed(&mut panel);
    let Command::Save {
        profile, reapply, ..
    } = &commands[1]
    else {
        panic!("expected a save");
    };
    assert_eq!(profile, "/p/cafe");
    assert!(!reapply);
}

#[test]
fn the_form_is_drawn_over_the_panel() {
    use ratatui::{Terminal, backend::TestBackend};
    let mut panel = with_networks(vec![saved("home", true)]);
    press(&mut panel, KeyCode::Char('e'));
    loaded(&mut panel);
    let mut terminal = Terminal::new(TestBackend::new(100, 24)).unwrap();
    terminal.draw(|f| panel.draw(f, f.area())).unwrap();
    let buffer = terminal.backend().buffer();
    let text: String = (0..24)
        .flat_map(|y| (0..100).map(move |x| (x, y)))
        .map(|(x, y)| buffer[(x, y)].symbol().to_owned())
        .collect();
    assert!(text.contains("IP of home") && text.contains("Addresses"));
}
