use sysdeck_core::netfilter::Verdict;

use super::*;

pub(super) fn a_rule() -> Rule {
    Rule {
        family: "ip".into(),
        table: "filter".into(),
        chain: "input".into(),
        iif: None,
        oif: None,
        not_iif: None,
        not_oif: None,
        protocol: None,
        dport: None,
        verdict: Verdict::Accept,
        packets: 0,
        bytes: 0,
    }
}

/// Delivers a job message to the panel, as the shell would.
pub(super) fn deliver(panel: &mut FirewallPanel, message: Message) {
    panel.apply(Box::new(message));
}

pub(super) fn press(panel: &mut FirewallPanel, focus: Focus, codes: &[KeyCode]) {
    for code in codes {
        panel.handle_key(*code, focus);
    }
}

#[test]
fn the_panel_introduces_itself() {
    let panel = FirewallPanel::new();
    assert_eq!(panel.id(), "firewall");
    assert_eq!(panel.title(), "Firewall");
    assert_eq!(panel.icon(), "\u{f132}");
    assert!(panel.help().contains("r: refresh"));
}

#[test]
fn the_catalogs_have_the_same_keys() {
    sysdeck_testutil::assert_same_keys(
        include_str!("../../locales/en-US.yml"),
        include_str!("../../locales/es-ES.yml"),
    );
}

mod loading;
mod tabs;

#[test]
fn each_manager_opens_only_while_its_firewall_is_in_use() {
    use sysdeck_core::{
        dbus::UnitState,
        firewall::{Backend, FirewallStatus},
    };

    for (backend, key, opens) in [
        (Backend::Firewalld, 'z', true),
        (Backend::Nftables, 'z', false),
        (Backend::Ufw, 'u', true),
        (Backend::Firewalld, 'u', false),
    ] {
        let mut panel = FirewallPanel::new();
        let services = vec![(backend, UnitState::Active)];
        panel.apply(Box::new(Message::Status(Ok(FirewallStatus { services }))));
        let jobs = panel.handle_key(KeyCode::Char(key), Focus::Work);
        assert_eq!((jobs.len() == 1, panel.captures_text()), (opens, opens));
        if opens {
            panel.handle_key(KeyCode::Esc, Focus::Work);
            assert!(!panel.captures_text());
        }
    }
}
