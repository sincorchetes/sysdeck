use super::*;
use crate::model::{Adapter, Device};

pub(super) fn adapter(powered: bool, discovering: bool) -> Adapter {
    Adapter {
        path: "/org/bluez/hci0".into(),
        alias: "laptop".into(),
        address: "00:11:22:33:44:55".into(),
        powered,
        discovering,
        sharing: false,
        discoverable: false,
    }
}

pub(super) fn device(name: &str, connected: bool, trusted: bool) -> Device {
    Device {
        path: format!("/org/bluez/hci0/dev_{name}"),
        address: "AA:BB:CC:DD:EE:FF".into(),
        alias: name.into(),
        paired: true,
        connected,
        trusted,
        rssi: None,
        battery: None,
        network: None,
    }
}

pub(super) fn snapshot(powered: bool, discovering: bool, devices: Vec<Device>) -> Snapshot {
    Snapshot {
        adapter: Some(adapter(powered, discovering)),
        devices,
    }
}

/// A panel that has been shown and has read this state.
pub(super) fn ready(snapshot: Snapshot) -> BluetoothPanel {
    let mut panel = BluetoothPanel::new();
    panel.on_open();
    panel.apply(Box::new(Message::Snapshot(Ok(snapshot))));
    panel
}

pub(super) fn two_devices() -> BluetoothPanel {
    ready(snapshot(
        true,
        false,
        vec![device("A", false, false), device("B", true, true)],
    ))
}

pub(super) fn press(panel: &mut BluetoothPanel, code: KeyCode) {
    assert!(panel.handle_key(code, Focus::Work).is_empty());
}

/// The commands the panel has sent, in order. The panel keeps its end of the channel
/// until the job takes it; the tests take it here instead of running the job.
pub(super) fn sent(panel: &mut BluetoothPanel) -> Vec<Command> {
    let mut receiver = panel
        .waiting
        .take()
        .expect("the job has not taken the commands");
    let mut commands = Vec::new();
    while let Ok(command) = receiver.try_recv() {
        commands.push(command);
    }
    commands
}

/// A panel that has not been shown yet, so its commands can be read back.
pub(super) fn unopened_with(snapshot: Snapshot) -> BluetoothPanel {
    let mut panel = BluetoothPanel::new();
    panel.status = Load::Ready(snapshot);
    panel
}

#[test]
fn the_panel_draws_through_the_trait() {
    use ratatui::{Terminal, backend::TestBackend};
    let mut panel = two_devices();
    let mut terminal = Terminal::new(TestBackend::new(100, 8)).unwrap();
    terminal.draw(|f| panel.draw(f, f.area())).unwrap();
    let buffer = terminal.backend().buffer();
    let text: String = (0..8)
        .flat_map(|y| (0..100).map(move |x| (x, y)))
        .map(|(x, y)| buffer[(x, y)].symbol().to_owned())
        .collect();
    assert!(text.contains("laptop") && text.contains("Connected"));
}

#[test]
fn nothing_is_asked_of_bluez_until_the_panel_is_shown() {
    let mut panel = BluetoothPanel::new();
    assert_eq!(panel.status, Load::Idle);
    assert_eq!(panel.on_open().len(), 1);
    assert_eq!(panel.status, Load::Loading);
    assert!(panel.on_open().is_empty(), "only the first time");
}

#[test]
fn the_state_the_job_reports_is_kept_and_so_is_a_failure() {
    let mut panel = BluetoothPanel::new();
    panel.apply(Box::new(Message::Snapshot(Err(Failure::Unavailable))));
    assert_eq!(panel.status, Load::Failed(Failure::Unavailable));
    panel.apply(Box::new(Message::Snapshot(Ok(Snapshot::default()))));
    assert_eq!(panel.status, Load::Ready(Snapshot::default()));
}

#[test]
fn messages_of_other_types_are_ignored() {
    let mut panel = BluetoothPanel::new();
    panel.apply(Box::new(7_u32));
    assert_eq!(panel.status, Load::Idle);
}

#[test]
fn the_cursor_moves_down_and_up_and_stops_at_the_ends() {
    let mut panel = two_devices();
    assert_eq!(panel.cursor(), 0);
    press(&mut panel, KeyCode::Char('k'));
    assert_eq!(panel.cursor(), 0);
    press(&mut panel, KeyCode::Char('j'));
    assert_eq!(panel.cursor(), 1);
    press(&mut panel, KeyCode::Down);
    assert_eq!(panel.cursor(), 1);
    press(&mut panel, KeyCode::Up);
    assert_eq!(panel.cursor(), 0);
}

#[test]
fn the_cursor_stays_on_its_device_when_the_list_is_reordered() {
    let mut panel = two_devices();
    press(&mut panel, KeyCode::Char('j'));
    assert_eq!(panel.devices()[panel.cursor()].alias, "B");
    let reordered = snapshot(
        true,
        false,
        vec![device("B", true, true), device("A", false, false)],
    );
    panel.apply(Box::new(Message::Snapshot(Ok(reordered))));
    assert_eq!(panel.devices()[panel.cursor()].alias, "B");
}

#[test]
fn the_cursor_goes_to_the_first_device_when_its_own_is_gone() {
    let mut panel = two_devices();
    press(&mut panel, KeyCode::Char('j'));
    let without = snapshot(true, false, vec![device("A", false, false)]);
    panel.apply(Box::new(Message::Snapshot(Ok(without))));
    assert_eq!(panel.cursor(), 0);
}

#[test]
fn keys_with_nothing_to_act_on_do_nothing() {
    let mut panel = unopened_with(snapshot(true, false, vec![]));
    for key in ['j', 'k', 'c', 't', 'x', 'P'] {
        press(&mut panel, KeyCode::Char(key));
    }
    assert!(sent(&mut panel).is_empty());
    assert!(!panel.captures_text());
    let mut panel = BluetoothPanel::new();
    for key in ['j', 'c', 't', 'x', 's', 'p', 'P'] {
        press(&mut panel, KeyCode::Char(key));
    }
    assert!(sent(&mut panel).is_empty());
}
