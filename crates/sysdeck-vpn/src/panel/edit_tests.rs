//! The key that edits the IP settings of a VPN.

use sysdeck_core::netconf::IpConfig;

use super::{
    tests::{press, sent, unopened},
    *,
};
use crate::model::tests::vpn;

fn loaded(panel: &mut VpnPanel) {
    panel.apply(Box::new(Message::Loaded(Ok(Box::default()))));
}

#[test]
fn e_asks_for_the_settings_and_the_form_opens_when_they_arrive() {
    let mut panel = unopened(vec![vpn("work", VpnState::Connected)]);
    press(&mut panel, KeyCode::Char('e'));
    assert!(panel.editor.is_none(), "not before they arrive");
    assert_eq!(
        sent(&mut panel),
        [Command::Load {
            profile: "/p/work".into()
        }]
    );
    loaded(&mut panel);
    assert!(panel.editor.is_some() && panel.captures_text());
    assert_eq!(panel.pending, 0);
}

#[test]
fn a_second_e_while_the_settings_are_on_their_way_asks_nothing_more() {
    let mut panel = unopened(vec![vpn("work", VpnState::Connected)]);
    press(&mut panel, KeyCode::Char('e'));
    press(&mut panel, KeyCode::Char('e'));
    assert_eq!(sent(&mut panel).len(), 1);
}

#[test]
fn settings_that_cannot_be_read_leave_a_notice_and_no_form() {
    let mut panel = unopened(vec![vpn("work", VpnState::Connected)]);
    press(&mut panel, KeyCode::Char('e'));
    panel.apply(Box::new(Message::Loaded(Err("denied".into()))));
    assert!(panel.editor.is_none());
    assert_eq!(panel.notice.as_deref(), Some("denied"));
    press(&mut panel, KeyCode::Char('e'));
    assert_eq!(sent(&mut panel).len(), 2, "it can be asked again");
}

#[test]
fn settings_nobody_asked_for_open_nothing() {
    let mut panel = unopened(vec![vpn("work", VpnState::Connected)]);
    loaded(&mut panel);
    assert!(panel.editor.is_none());
}

#[test]
fn while_the_form_is_open_the_keys_are_for_it_and_not_for_the_list() {
    let mut panel = unopened(vec![vpn("work", VpnState::Connected)]);
    press(&mut panel, KeyCode::Char('e'));
    loaded(&mut panel);
    for key in ['x', 'j', 'c'] {
        press(&mut panel, KeyCode::Char(key));
    }
    assert_eq!(sent(&mut panel).len(), 1, "only the load");
    assert!(panel.deleting.is_none());
}

#[test]
fn escape_closes_the_form_and_sends_nothing() {
    let mut panel = unopened(vec![vpn("work", VpnState::Connected)]);
    press(&mut panel, KeyCode::Char('e'));
    loaded(&mut panel);
    press(&mut panel, KeyCode::Esc);
    assert!(panel.editor.is_none() && !panel.captures_text());
    assert_eq!(sent(&mut panel).len(), 1, "only the load");
}

fn confirmed(panel: &mut VpnPanel) -> Vec<Command> {
    press(panel, KeyCode::Char('e'));
    loaded(panel);
    press(panel, KeyCode::Enter);
    press(panel, KeyCode::Char('y'));
    assert!(panel.editor.is_none());
    sent(panel)
}

#[test]
fn a_confirmed_form_for_a_vpn_that_is_up_saves_and_connects_it_again() {
    let mut panel = unopened(vec![vpn("work", VpnState::Connected)]);
    let commands = confirmed(&mut panel);
    let save = Command::Save {
        profile: "/p/work".into(),
        ip: Box::new(IpConfig::default()),
        reapply: true,
    };
    assert_eq!(commands[1], save);
    assert_eq!(panel.pending, 1);
}

#[test]
fn a_confirmed_form_for_a_vpn_that_is_down_saves_without_connecting_it() {
    let mut panel = unopened(vec![vpn("home", VpnState::Inactive)]);
    let commands = confirmed(&mut panel);
    let Command::Save { reapply, .. } = &commands[1] else {
        panic!("expected a save");
    };
    assert!(!reapply);
}

#[test]
fn the_form_is_drawn_over_the_panel() {
    use ratatui::{Terminal, backend::TestBackend};
    let mut panel = unopened(vec![vpn("work", VpnState::Connected)]);
    press(&mut panel, KeyCode::Char('e'));
    loaded(&mut panel);
    let mut terminal = Terminal::new(TestBackend::new(100, 24)).unwrap();
    terminal.draw(|f| panel.draw(f, f.area())).unwrap();
    let buffer = terminal.backend().buffer();
    let text: String = (0..24)
        .flat_map(|y| (0..100).map(move |x| (x, y)))
        .map(|(x, y)| buffer[(x, y)].symbol().to_owned())
        .collect();
    assert!(text.contains("IP of work") && text.contains("Addresses"));
}
