//! The key that edits how the saved profile of an interface behaves.

use sysdeck_core::wired_settings::{MacMode, Metered, Negotiation, WakeOnLan, WiredSettings};

use super::{tests::unopened, *};
use crate::model::tests::link;

fn settings() -> WiredSettings {
    WiredSettings {
        autoconnect: true,
        priority: 0,
        metered: Metered::Unknown,
        mac: MacMode::Default,
        mtu: 0,
        negotiation: Negotiation::Default,
        wake_on_lan: WakeOnLan::Default,
    }
}

fn with_profile(state: LinkState) -> EthernetPanel {
    let mut eth0 = link("eth0", state);
    eth0.profile = Some("/p/1".into());
    unopened(vec![eth0])
}

fn press(panel: &mut EthernetPanel, keys: &[KeyCode]) {
    for key in keys {
        assert!(panel.handle_key(*key, Focus::Work).is_empty());
    }
}

fn sent(panel: &mut EthernetPanel) -> Vec<Command> {
    let mut receiver = panel.waiting.take().expect("the job has not taken them");
    std::iter::from_fn(|| receiver.try_recv().ok()).collect()
}

fn loaded(panel: &mut EthernetPanel) {
    panel.apply(Box::new(Message::Behavior(Ok(Box::new(settings())))));
}

#[test]
fn o_asks_for_the_settings_and_the_form_opens_when_they_arrive() {
    let mut panel = with_profile(LinkState::Connected);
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
fn an_interface_with_no_profile_or_in_a_bond_says_so_and_asks_nothing() {
    let mut panel = unopened(vec![link("eth0", LinkState::Connected)]);
    press(&mut panel, &[KeyCode::Char('o')]);
    assert!(panel.notice.is_some() && sent(&mut panel).is_empty());
    let mut member = link("eth1", LinkState::Connected);
    member.profile = Some("/p/2".into());
    member.master = Some("bond0".into());
    let mut panel = unopened(vec![member]);
    press(&mut panel, &[KeyCode::Char('o')]);
    assert!(panel.notice.as_deref().unwrap().contains("bond0"));
    assert!(sent(&mut panel).is_empty());
}

#[test]
fn settings_that_cannot_be_read_leave_a_notice_and_no_form() {
    let mut panel = with_profile(LinkState::Connected);
    press(&mut panel, &[KeyCode::Char('o')]);
    panel.apply(Box::new(Message::Behavior(Err("denied".into()))));
    assert!(panel.behavior.form.is_none());
    assert_eq!(panel.notice.as_deref(), Some("denied"));
}

#[test]
fn a_second_o_asks_nothing_more_and_settings_nobody_asked_for_open_nothing() {
    let mut panel = with_profile(LinkState::Connected);
    press(&mut panel, &[KeyCode::Char('o'), KeyCode::Char('o')]);
    assert_eq!(sent(&mut panel).len(), 1);
    let mut other = with_profile(LinkState::Connected);
    loaded(&mut other);
    assert!(other.behavior.form.is_none());
}

#[test]
fn a_confirmed_save_sends_the_settings_and_reconnects_an_interface_in_use() {
    let mut panel = with_profile(LinkState::Connected);
    press(&mut panel, &[KeyCode::Char('o')]);
    loaded(&mut panel);
    press(
        &mut panel,
        &[KeyCode::Char(' '), KeyCode::Enter, KeyCode::Char('y')],
    );
    assert!(panel.behavior.form.is_none());
    let save = Command::SaveSettings {
        interface: "/nm/eth0".into(),
        profile: "/p/1".into(),
        settings: Box::new(WiredSettings {
            autoconnect: false,
            ..settings()
        }),
        reapply: true,
    };
    assert_eq!(sent(&mut panel).last(), Some(&save));
}

#[test]
fn a_wrong_number_is_refused_in_the_form_and_nothing_is_sent() {
    let mut panel = with_profile(LinkState::Connected);
    press(&mut panel, &[KeyCode::Char('o')]);
    loaded(&mut panel);
    press(
        &mut panel,
        &[
            KeyCode::Tab,
            KeyCode::Char('-'),
            KeyCode::Char('-'),
            KeyCode::Enter,
        ],
    );
    let form = panel.behavior.form.as_ref().unwrap();
    assert_eq!(form.focus_row(), 1);
    press(&mut panel, &[KeyCode::Esc]);
    assert!(panel.behavior.form.is_none());
    assert_eq!(sent(&mut panel).len(), 1, "only the request to read");
}

#[test]
fn the_key_is_in_the_help_of_the_panel() {
    let groups = with_profile(LinkState::Connected).shortcuts();
    assert!(
        groups
            .iter()
            .flat_map(|g| g.shortcuts.iter())
            .any(|s| s.keys == "o")
    );
}
