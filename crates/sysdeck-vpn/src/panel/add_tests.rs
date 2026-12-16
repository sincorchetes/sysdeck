//! The key that adds a VPN of one of the plugins NetworkManager has.

use sysdeck_core::vpn_plugins::Plugin;

use super::{
    tests::{press, sent, unopened},
    *,
};
use crate::{model::tests::vpn, nm::Report};

fn plugin(name: &str) -> Plugin {
    Plugin {
        name: name.into(),
        service: format!("org.freedesktop.NetworkManager.{name}"),
    }
}

fn type_in(panel: &mut VpnPanel, text: &str) {
    for c in text.chars() {
        press(panel, KeyCode::Char(c));
    }
}

/// A panel whose form for adding is open, with these plugins installed.
fn adding(vpns: Vec<Vpn>) -> VpnPanel {
    let mut panel = unopened(vpns);
    press(&mut panel, KeyCode::Char('a'));
    panel.apply(Box::new(Message::Plugins(vec![
        plugin("l2tp"),
        plugin("openvpn"),
    ])));
    panel
}

#[test]
fn a_asks_which_plugins_there_are_and_the_form_opens_when_they_come() {
    let mut panel = unopened(vec![]);
    press(&mut panel, KeyCode::Char('a'));
    assert_eq!(sent(&mut panel), [Command::LoadPlugins]);
    assert!(panel.adding.form.is_none() && panel.pending == 1);
    panel.apply(Box::new(Message::Plugins(vec![plugin("openvpn")])));
    assert!(panel.adding.form.is_some() && panel.captures_text());
    assert_eq!(panel.pending, 0);
}

#[test]
fn plugins_nobody_asked_for_open_nothing() {
    let mut panel = unopened(vec![]);
    panel.apply(Box::new(Message::Plugins(vec![plugin("openvpn")])));
    assert!(panel.adding.form.is_none());
}

#[test]
fn asking_twice_while_waiting_sends_one_request() {
    let mut panel = unopened(vec![]);
    press(&mut panel, KeyCode::Char('a'));
    press(&mut panel, KeyCode::Char('a'));
    assert_eq!(sent(&mut panel).len(), 1);
}

#[test]
fn the_chosen_plugin_and_the_name_are_sent_to_the_job() {
    let mut panel = adding(vec![]);
    press(&mut panel, KeyCode::Right);
    press(&mut panel, KeyCode::Tab);
    type_in(&mut panel, " office");
    press(&mut panel, KeyCode::Enter);
    assert!(panel.adding.form.is_none());
    let command = Command::Create {
        service: "org.freedesktop.NetworkManager.openvpn".into(),
        name: "office".into(),
    };
    assert_eq!(sent(&mut panel), [Command::LoadPlugins, command]);
}

#[test]
fn a_missing_or_taken_name_is_refused_and_the_form_stays() {
    let mut panel = adding(vec![vpn("work", VpnState::Inactive)]);
    press(&mut panel, KeyCode::Enter);
    assert!(panel.adding.form.is_some(), "no name");
    press(&mut panel, KeyCode::Tab);
    type_in(&mut panel, "work");
    press(&mut panel, KeyCode::Enter);
    assert!(panel.adding.form.is_some(), "taken name");
    assert_eq!(sent(&mut panel), [Command::LoadPlugins]);
}

#[test]
fn the_last_but_one_choice_is_wireguard_which_leads_to_the_import() {
    let mut panel = adding(vec![]);
    press(&mut panel, KeyCode::Left);
    press(&mut panel, KeyCode::Left);
    press(&mut panel, KeyCode::Enter);
    assert!(panel.adding.form.is_none() && panel.importing.is_some());
}

#[test]
fn escape_closes_the_form_and_sends_nothing_more() {
    let mut panel = adding(vec![]);
    press(&mut panel, KeyCode::Esc);
    assert!(panel.adding.form.is_none() && !panel.captures_text());
    assert_eq!(sent(&mut panel), [Command::LoadPlugins]);
}

#[test]
fn a_vpn_that_was_added_gets_the_cursor_and_its_options_are_asked_for() {
    let mut panel = unopened(vec![vpn("a", VpnState::Inactive)]);
    panel.pending = 1;
    let report = Report {
        profile: "/new".into(),
        name: "office".into(),
        ignored: vec![],
    };
    panel.apply(Box::new(Message::Created(Ok(report))));
    assert_eq!(panel.selected.as_deref(), Some("/new"));
    assert!(panel.info.as_ref().unwrap().contains("office"));
    assert_eq!(
        sent(&mut panel),
        [Command::LoadOptions {
            profile: "/new".into()
        }]
    );
}

#[test]
fn a_vpn_that_could_not_be_added_says_why() {
    let mut panel = unopened(vec![]);
    panel.pending = 1;
    panel.apply(Box::new(Message::Created(Err("no".into()))));
    assert_eq!(panel.notice.as_deref(), Some("no"));
    assert_eq!(panel.pending, 0);
    assert!(panel.options.form.is_none());
}

#[test]
fn a_failed_request_for_the_plugins_lets_a_ask_again() {
    let mut panel = unopened(vec![]);
    press(&mut panel, KeyCode::Char('a'));
    panel.apply(Box::new(Message::Done(Err("late".into()))));
    assert_eq!((panel.pending, panel.notice.as_deref()), (0, Some("late")));
    press(&mut panel, KeyCode::Char('a'));
    assert_eq!(
        sent(&mut panel),
        [Command::LoadPlugins, Command::LoadPlugins]
    );
}

#[test]
fn a_a_that_found_the_queue_full_waits_for_nothing() {
    let mut panel = unopened(vec![vpn("home", VpnState::Inactive)]);
    for _ in 0..=super::QUEUED_COMMANDS {
        press(&mut panel, KeyCode::Enter);
    }
    press(&mut panel, KeyCode::Char('a'));
    // The plugins of an earlier answer must not open a form nobody asked for.
    panel.apply(Box::new(Message::Plugins(vec![plugin("openvpn")])));
    assert!(panel.adding.form.is_none());
}
