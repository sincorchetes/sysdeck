//! The key that edits how a saved network behaves.

use sysdeck_core::wifi_settings::{Band, MacMode, Metered, PowerSave, WifiSettings};

use super::{
    tests::{network, snapshot, unopened},
    *,
};

fn settings() -> WifiSettings {
    WifiSettings {
        autoconnect: true,
        priority: 0,
        metered: Metered::Unknown,
        mac: MacMode::Default,
        bssid: String::new(),
        band: Band::Any,
        power_save: PowerSave::Default,
    }
}

fn panel(saved: Option<&str>, active: bool) -> WifiPanel {
    let net = Network {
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

fn sent(panel: &mut WifiPanel) -> Vec<Command> {
    let mut receiver = panel.waiting.take().expect("the job has not taken them");
    std::iter::from_fn(|| receiver.try_recv().ok()).collect()
}

fn loaded(panel: &mut WifiPanel) {
    panel.apply(Box::new(Message::Behavior(Ok(Box::new(settings())))));
}

#[test]
fn o_asks_for_the_settings_and_the_form_opens_when_they_arrive() {
    let mut panel = panel(Some("/p/1"), false);
    press(&mut panel, &[KeyCode::Char('o')]);
    assert!(panel.behavior.form.is_none(), "not before they arrive");
    let ask = Command::LoadSettings {
        profile: "/p/1".into(),
    };
    assert_eq!(sent(&mut panel), [ask]);
    loaded(&mut panel);
    assert!(panel.behavior.form.is_some() && panel.captures_text());
    assert_eq!(panel.pending, 0);
}

#[test]
fn a_network_with_no_profile_says_to_join_it_first() {
    let mut panel = panel(None, false);
    press(&mut panel, &[KeyCode::Char('o')]);
    assert!(panel.notice.is_some());
    assert!(sent(&mut panel).is_empty());
}

#[test]
fn a_second_o_while_the_settings_are_on_their_way_asks_nothing_more() {
    let mut panel = panel(Some("/p/1"), false);
    press(&mut panel, &[KeyCode::Char('o'), KeyCode::Char('o')]);
    assert_eq!(sent(&mut panel).len(), 1);
}

#[test]
fn settings_that_cannot_be_read_leave_a_notice_and_no_form() {
    let mut panel = panel(Some("/p/1"), false);
    press(&mut panel, &[KeyCode::Char('o')]);
    panel.apply(Box::new(Message::Behavior(Err("denied".into()))));
    assert!(panel.behavior.form.is_none());
    assert_eq!(panel.notice.as_deref(), Some("denied"));
    press(&mut panel, &[KeyCode::Char('o')]);
    assert_eq!(sent(&mut panel).len(), 2, "it can be asked again");
}

#[test]
fn settings_nobody_asked_for_open_nothing() {
    let mut panel = panel(Some("/p/1"), false);
    loaded(&mut panel);
    assert!(panel.behavior.form.is_none());
}

#[test]
fn a_confirmed_save_sends_the_settings_and_reconnects_the_network_in_use() {
    let mut panel = panel(Some("/p/1"), true);
    press(&mut panel, &[KeyCode::Char('o')]);
    loaded(&mut panel);
    press(
        &mut panel,
        &[KeyCode::Char(' '), KeyCode::Enter, KeyCode::Char('y')],
    );
    assert!(panel.behavior.form.is_none());
    let save = Command::SaveSettings {
        interface: "/nm/wlan0".into(),
        profile: "/p/1".into(),
        settings: Box::new(WifiSettings {
            autoconnect: false,
            ..settings()
        }),
        reapply: true,
    };
    assert_eq!(sent(&mut panel).last(), Some(&save));
}

#[test]
fn escape_closes_the_form_and_sends_nothing_more() {
    let mut panel = panel(Some("/p/1"), false);
    press(&mut panel, &[KeyCode::Char('o')]);
    loaded(&mut panel);
    press(&mut panel, &[KeyCode::Esc]);
    assert!(panel.behavior.form.is_none() && !panel.captures_text());
    assert_eq!(sent(&mut panel).len(), 1);
}

#[test]
fn the_key_is_in_the_help_of_the_panel() {
    let groups = panel(None, false).shortcuts();
    assert!(
        groups
            .iter()
            .flat_map(|g| g.shortcuts.iter())
            .any(|s| s.keys == "o")
    );
}
