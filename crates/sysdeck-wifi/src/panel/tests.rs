use super::*;
use crate::model::Security;

fn interface(state: LinkState) -> Interface {
    Interface {
        path: "/nm/wlan0".into(),
        name: "wlan0".into(),
        state,
    }
}

pub(crate) fn network(ssid: &str, strength: u8, active: bool) -> Network {
    Network {
        path: format!("/ap/{ssid}"),
        ssid: ssid.into(),
        strength,
        security: Security::Wpa2,
        frequency_mhz: 5180,
        active,
        saved: None,
        saved_uuid: None,
    }
}

pub(crate) fn snapshot(enabled: bool, state: LinkState, networks: Vec<Network>) -> Snapshot {
    Snapshot {
        enabled,
        hardware_enabled: true,
        interface: Some(interface(state)),
        networks,
        ..Snapshot::default()
    }
}

/// A panel that has been shown and has read this state.
pub(crate) fn ready(snapshot: Snapshot) -> WifiPanel {
    let mut panel = WifiPanel::new();
    panel.on_open();
    panel.apply(Box::new(Message::Snapshot(Ok(snapshot))));
    panel
}

fn connected() -> WifiPanel {
    ready(snapshot(
        true,
        LinkState::Connected,
        vec![network("home", 80, true), network("cafe", 50, false)],
    ))
}

pub(crate) fn press(panel: &mut WifiPanel, code: KeyCode) {
    assert!(panel.handle_key(code, Focus::Work).is_empty());
}

/// The commands the panel has sent, in order. The panel keeps its end of the channel
/// until the job takes it; the tests take it here instead of running the job.
fn sent(panel: &mut WifiPanel) -> Vec<Command> {
    let mut receiver = panel.waiting.take().expect("the job has not taken them");
    let mut commands = Vec::new();
    while let Ok(command) = receiver.try_recv() {
        commands.push(command);
    }
    commands
}

/// A panel that has not been shown yet, so its commands can be read back.
pub(crate) fn unopened(snapshot: Snapshot) -> WifiPanel {
    let mut panel = WifiPanel::new();
    panel.status = Load::Ready(snapshot);
    panel
}

#[test]
fn nothing_is_asked_until_the_panel_is_shown() {
    let mut panel = WifiPanel::new();
    assert_eq!(panel.status, Load::Idle);
    assert_eq!(panel.on_open().len(), 1);
    assert_eq!(panel.status, Load::Loading);
    assert!(panel.on_open().is_empty(), "only the first time");
}

#[test]
fn the_state_the_job_reports_is_kept_and_so_is_a_failure() {
    let mut panel = WifiPanel::new();
    panel.apply(Box::new(Message::Snapshot(Err(Failure::Unavailable))));
    assert_eq!(panel.status, Load::Failed(Failure::Unavailable));
    panel.apply(Box::new(Message::Snapshot(Ok(Snapshot::default()))));
    assert_eq!(panel.status, Load::Ready(Snapshot::default()));
}

#[test]
fn messages_of_other_types_are_ignored() {
    let mut panel = WifiPanel::new();
    panel.apply(Box::new(7_u32));
    assert_eq!(panel.status, Load::Idle);
}

#[test]
fn the_cursor_moves_and_stays_on_the_list() {
    let mut panel = connected();
    assert_eq!(panel.cursor(), 0);
    press(&mut panel, KeyCode::Char('j'));
    press(&mut panel, KeyCode::Down);
    assert_eq!(panel.cursor(), 1, "not past the last");
    press(&mut panel, KeyCode::Char('k'));
    press(&mut panel, KeyCode::Up);
    assert_eq!(panel.cursor(), 0, "not before the first");
}

#[test]
fn the_cursor_follows_its_network_when_the_list_reorders() {
    let mut panel = connected();
    press(&mut panel, KeyCode::Char('j'));
    let louder = vec![network("cafe", 99, false), network("home", 80, true)];
    panel.apply(Box::new(Message::Snapshot(Ok(snapshot(
        true,
        LinkState::Connected,
        louder,
    )))));
    assert_eq!(panel.cursor(), 0, "cafe moved up and the cursor with it");
}

#[test]
fn keys_do_nothing_while_the_sidebar_has_the_focus() {
    let mut panel = connected();
    assert!(
        panel
            .handle_key(KeyCode::Char('j'), Focus::Sidebar)
            .is_empty()
    );
    assert_eq!(panel.cursor(), 0);
    assert_eq!(panel.pending, 0);
}

#[test]
fn s_asks_for_a_scan_of_the_interface() {
    let mut panel = unopened(snapshot(true, LinkState::Connected, vec![]));
    press(&mut panel, KeyCode::Char('s'));
    assert_eq!(panel.pending, 1);
    let interface = "/nm/wlan0".to_owned();
    assert_eq!(sent(&mut panel), [Command::Scan { interface }]);
}

#[test]
fn a_scan_with_the_radio_off_says_to_turn_it_on_first() {
    let mut panel = unopened(snapshot(false, LinkState::Unavailable, vec![]));
    press(&mut panel, KeyCode::Char('s'));
    assert!(sent(&mut panel).is_empty());
    assert!(panel.notice.as_deref().unwrap().contains("Turn WiFi on"));
}

#[test]
fn p_turns_the_radio_off_and_on() {
    let mut on = unopened(snapshot(true, LinkState::Connected, vec![]));
    press(&mut on, KeyCode::Char('p'));
    assert_eq!(sent(&mut on), [Command::Radio { on: false }]);
    let mut off = unopened(snapshot(false, LinkState::Unavailable, vec![]));
    press(&mut off, KeyCode::Char('p'));
    assert_eq!(sent(&mut off), [Command::Radio { on: true }]);
}

#[test]
fn a_hardware_switch_cannot_be_undone_from_here() {
    let mut panel = unopened(Snapshot {
        hardware_enabled: false,
        ..snapshot(false, LinkState::Unavailable, vec![])
    });
    press(&mut panel, KeyCode::Char('p'));
    assert!(sent(&mut panel).is_empty());
    assert!(panel.notice.as_deref().unwrap().contains("switch"));
}

#[test]
fn d_leaves_the_network_only_when_there_is_one_to_leave() {
    for (state, expected) in [
        (LinkState::Connected, 1),
        (LinkState::Connecting, 1),
        (LinkState::Disconnected, 0),
        (LinkState::Unavailable, 0),
    ] {
        let mut panel = unopened(snapshot(true, state, vec![]));
        press(&mut panel, KeyCode::Char('d'));
        assert_eq!(sent(&mut panel).len(), expected, "{state:?}");
    }
}

#[test]
fn without_an_interface_the_keys_ask_nothing() {
    let mut panel = unopened(Snapshot::default());
    for key in ['s', 'd', 'p'] {
        press(&mut panel, KeyCode::Char(key));
    }
    assert!(sent(&mut panel).is_empty());
    let mut idle = WifiPanel::new();
    for key in ['s', 'd', 'p'] {
        press(&mut idle, KeyCode::Char(key));
    }
    assert!(sent(&mut idle).is_empty());
}

#[test]
fn a_command_that_fails_leaves_a_notice_that_the_next_key_clears() {
    let mut panel = connected();
    panel.pending = 1;
    panel.apply(Box::new(Message::Done(Err("no".into()))));
    assert_eq!((panel.pending, panel.notice.as_deref()), (0, Some("no")));
    press(&mut panel, KeyCode::Char('j'));
    assert_eq!(panel.notice, None);
}

#[test]
fn a_command_that_works_leaves_no_notice_and_the_count_never_goes_below_zero() {
    let mut panel = connected();
    panel.apply(Box::new(Message::Done(Ok(()))));
    assert_eq!((panel.pending, panel.notice.as_deref()), (0, None));
}

#[test]
fn a_full_queue_says_it_is_busy() {
    let mut panel = unopened(snapshot(true, LinkState::Connected, vec![]));
    for _ in 0..=QUEUED_COMMANDS {
        press(&mut panel, KeyCode::Char('s'));
    }
    assert_eq!(panel.pending, QUEUED_COMMANDS);
    assert!(panel.notice.is_some());
}

#[test]
fn the_keys_are_listed_for_the_help() {
    let groups = connected().shortcuts();
    assert_eq!(groups.len(), 1);
}

#[test]
fn the_panel_draws_through_the_trait() {
    use ratatui::{Terminal, backend::TestBackend};
    let mut panel = connected();
    let mut terminal = Terminal::new(TestBackend::new(100, 8)).unwrap();
    terminal.draw(|f| panel.draw(f, f.area())).unwrap();
    let buffer = terminal.backend().buffer();
    let text: String = (0..8)
        .flat_map(|y| (0..100).map(move |x| (x, y)))
        .map(|(x, y)| buffer[(x, y)].symbol().to_owned())
        .collect();
    assert!(text.contains("wlan0") && text.contains("home"));
}
