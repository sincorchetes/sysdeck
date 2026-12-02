//! The key that edits the options of the plugin of a VPN.

use super::{
    tests::{press, sent, unopened},
    *,
};
use crate::model::{Kind, tests::vpn};

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

fn loaded(panel: &mut VpnPanel) {
    let options = pairs(&[("gateway", "vpn.example.org")]);
    panel.apply(Box::new(Message::Options(Ok(options))));
}

fn work() -> VpnPanel {
    unopened(vec![vpn("work", VpnState::Connected)])
}

#[test]
fn o_asks_for_the_options_and_the_form_opens_when_they_arrive() {
    let mut panel = work();
    press(&mut panel, KeyCode::Char('o'));
    assert!(panel.options.form.is_none(), "not before they arrive");
    let ask = Command::LoadOptions {
        profile: "/p/work".into(),
    };
    assert_eq!(sent(&mut panel), [ask]);
    loaded(&mut panel);
    assert!(panel.options.form.is_some() && panel.captures_text());
    assert_eq!(panel.pending, 0);
}

#[test]
fn a_wireguard_vpn_says_it_has_no_plugin_options_and_asks_nothing() {
    let wireguard = crate::model::Vpn {
        kind: Kind::WireGuard,
        ..vpn("home", VpnState::Inactive)
    };
    let mut panel = unopened(vec![wireguard]);
    press(&mut panel, KeyCode::Char('o'));
    assert!(panel.notice.is_some());
    assert!(sent(&mut panel).is_empty());
}

#[test]
fn a_second_o_while_the_options_are_on_their_way_asks_nothing_more() {
    let mut panel = work();
    press(&mut panel, KeyCode::Char('o'));
    press(&mut panel, KeyCode::Char('o'));
    assert_eq!(sent(&mut panel).len(), 1);
}

#[test]
fn options_that_cannot_be_read_leave_a_notice_and_no_form() {
    let mut panel = work();
    press(&mut panel, KeyCode::Char('o'));
    panel.apply(Box::new(Message::Options(Err("denied".into()))));
    assert!(panel.options.form.is_none());
    assert_eq!(panel.notice.as_deref(), Some("denied"));
    press(&mut panel, KeyCode::Char('o'));
    assert_eq!(sent(&mut panel).len(), 2, "it can be asked again");
}

#[test]
fn options_nobody_asked_for_open_nothing() {
    let mut panel = work();
    loaded(&mut panel);
    assert!(panel.options.form.is_none());
}

#[test]
fn escape_closes_the_form_and_sends_nothing_more() {
    let mut panel = work();
    press(&mut panel, KeyCode::Char('o'));
    loaded(&mut panel);
    press(&mut panel, KeyCode::Esc);
    assert!(panel.options.form.is_none() && !panel.captures_text());
    assert_eq!(sent(&mut panel).len(), 1, "only the first request");
}

#[test]
fn a_confirmed_save_sends_the_options_and_reconnects_a_vpn_that_is_up() {
    let mut panel = work();
    press(&mut panel, KeyCode::Char('o'));
    loaded(&mut panel);
    for key in ["e", "!", "\n"] {
        let code = if key == "\n" {
            KeyCode::Enter
        } else {
            KeyCode::Char(key.chars().next().unwrap())
        };
        press(&mut panel, code);
    }
    press(&mut panel, KeyCode::Char('s'));
    press(&mut panel, KeyCode::Char('y'));
    assert!(panel.options.form.is_none());
    let save = Command::SaveOptions {
        profile: "/p/work".into(),
        options: pairs(&[("gateway", "vpn.example.org!")]),
        reapply: true,
    };
    assert_eq!(sent(&mut panel).last(), Some(&save));
}

#[test]
fn j_and_k_are_typed_into_the_form_and_not_taken_by_the_list() {
    let mut panel = unopened(vec![
        vpn("one", VpnState::Connected),
        vpn("two", VpnState::Inactive),
    ]);
    press(&mut panel, KeyCode::Char('o'));
    loaded(&mut panel);
    press(&mut panel, KeyCode::Char('e'));
    press(&mut panel, KeyCode::Char('j'));
    assert_eq!(panel.current().unwrap().name, "one");
}

#[test]
fn the_key_is_in_the_help_of_the_panel() {
    let groups = work().shortcuts();
    assert!(
        groups
            .iter()
            .flat_map(|g| g.shortcuts.iter())
            .any(|s| s.keys == "o")
    );
}
