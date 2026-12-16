//! Adding a WireGuard VPN by filling it in.

use sysdeck_core::vpn_plugins::Plugin;

use super::{
    tests::{press, sent, unopened},
    *,
};
use crate::model::tests::vpn;

const KEY: &str = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=";

fn type_in(panel: &mut VpnPanel, text: &str) {
    for c in text.chars() {
        press(panel, KeyCode::Char(c));
    }
}

/// The add form with the last choice (WireGuard, filled in) and this name typed.
fn choosing(vpns: Vec<crate::model::Vpn>, name: &str) -> VpnPanel {
    let mut panel = unopened(vpns);
    press(&mut panel, KeyCode::Char('a'));
    let plugin = Plugin {
        name: "openvpn".into(),
        service: "org.freedesktop.NetworkManager.openvpn".into(),
    };
    panel.apply(Box::new(Message::Plugins(vec![plugin])));
    press(&mut panel, KeyCode::Left);
    press(&mut panel, KeyCode::Tab);
    type_in(&mut panel, name);
    panel
}

/// Fills the rows of the WireGuard form in order.
fn fill(panel: &mut VpnPanel) {
    let values = [
        KEY,
        "10.0.0.2/32",
        "",
        "",
        "",
        KEY,
        "",
        "vpn.example.org:51820",
        "",
        "",
    ];
    for value in values {
        type_in(panel, value);
        press(panel, KeyCode::Tab);
    }
}

#[test]
fn the_last_choice_opens_the_rows_with_the_name_given() {
    let mut panel = choosing(vec![], "home");
    press(&mut panel, KeyCode::Enter);
    assert!(panel.adding.form.is_none() && panel.adding.is_open());
    assert!(panel.captures_text());
    assert_eq!(sent(&mut panel), [Command::LoadPlugins]);
}

#[test]
fn a_missing_or_taken_name_keeps_the_choice_open() {
    let mut panel = choosing(vec![vpn("home", VpnState::Inactive)], "home");
    press(&mut panel, KeyCode::Enter);
    assert!(panel.adding.form.is_some(), "taken name");
    let mut panel = choosing(vec![], "");
    press(&mut panel, KeyCode::Enter);
    assert!(panel.adding.form.is_some(), "no name");
}

#[test]
fn the_filled_in_rows_are_sent_to_the_job_and_close() {
    let mut panel = choosing(vec![], " home ");
    press(&mut panel, KeyCode::Enter);
    fill(&mut panel);
    press(&mut panel, KeyCode::Enter);
    assert!(!panel.adding.is_open() && !panel.captures_text());
    let sent = sent(&mut panel);
    let Some(Command::CreateWireGuard { name, config }) = sent.last() else {
        panic!("a WireGuard VPN was asked for: {sent:?}");
    };
    assert_eq!(name, "home");
    assert!(config.0.contains(&format!("PrivateKey = {KEY}")));
    assert_eq!(panel.pending, 1);
}

#[test]
fn what_is_not_valid_never_leaves_the_panel() {
    let mut panel = choosing(vec![], "home");
    press(&mut panel, KeyCode::Enter);
    press(&mut panel, KeyCode::Enter);
    assert!(panel.adding.is_open());
    assert_eq!(sent(&mut panel), [Command::LoadPlugins]);
}

#[test]
fn escape_closes_the_rows_and_sends_nothing() {
    let mut panel = choosing(vec![], "home");
    press(&mut panel, KeyCode::Enter);
    press(&mut panel, KeyCode::Esc);
    assert!(!panel.adding.is_open() && !panel.captures_text());
    assert_eq!(sent(&mut panel), [Command::LoadPlugins]);
}

#[test]
fn the_form_of_adding_is_drawn_and_a_name_has_no_control_characters() {
    use ratatui::{Terminal, backend::TestBackend};
    let mut panel = choosing(vec![], "ho\u{7}me");
    let mut terminal = Terminal::new(TestBackend::new(100, 30)).unwrap();
    terminal.draw(|f| panel.draw(f, f.area())).unwrap();
    let buffer = terminal.backend().buffer();
    let screen: String = (0..30)
        .flat_map(|y| (0..100).map(move |x| (x, y)))
        .map(|(x, y)| buffer[(x, y)].symbol().to_string())
        .collect();
    assert!(
        screen.contains("Plugin") && screen.contains("home"),
        "{screen}"
    );
}
