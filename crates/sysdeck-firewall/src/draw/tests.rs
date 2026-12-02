use crossterm::event::KeyCode;
use ratatui::{Terminal, backend::TestBackend, style::Color};
use sysdeck_core::{
    dbus::UnitState,
    firewall::{Backend, FirewallStatus},
    netfilter::{Rule, Verdict},
};
use sysdeck_panel::{Focus, PanelView};

use super::*;
use crate::{Message, RulesFailure};

fn render_sized(panel: &mut FirewallPanel, width: u16, height: u16) -> String {
    let mut term = Terminal::new(TestBackend::new(width, height)).unwrap();
    term.draw(|f| draw(panel, f, f.area())).unwrap();
    term.backend().to_string()
}

fn rule(iif: &str, chain: &str) -> Rule {
    Rule {
        family: "ip".into(),
        table: "filter".into(),
        chain: chain.into(),
        iif: Some(iif.into()),
        oif: None,
        not_iif: None,
        not_oif: None,
        protocol: Some("tcp".into()),
        dport: Some(22),
        verdict: Verdict::Jump("nixos-fw-accept".into()),
        packets: 0,
        bytes: 18_144_551_866,
    }
}

fn status() -> Message {
    Message::Status(Ok(FirewallStatus {
        services: vec![(Backend::FirewallService, UnitState::Active)],
    }))
}

fn deliver(panel: &mut FirewallPanel, message: Message) {
    panel.apply(Box::new(message));
}

/// A panel that was opened (so it started loading the rules) with its status and rules in.
fn with_rules(rules: Vec<Rule>) -> FirewallPanel {
    let mut panel = FirewallPanel::new();
    panel.on_open();
    deliver(&mut panel, status());
    deliver(&mut panel, Message::Rules(Ok(rules)));
    panel
}

/// Jumps to a tab by its digit (1 = Status, 2 = All, 3...).
fn open_tab(panel: &mut FirewallPanel, digit: char) {
    panel.handle_key(KeyCode::Char(digit), Focus::Work);
}

#[test]
fn a_new_panel_shows_the_status_loading() {
    let out = render_sized(&mut FirewallPanel::new(), 60, 8);
    assert!(out.contains("Loading firewall status"), "{out}");
}

#[test]
fn the_tab_bar_names_status_all_and_every_interface() {
    let mut panel = with_rules(vec![rule("tailscale0", "a"), rule("lo", "b")]);
    let out = render_sized(&mut panel, 90, 20);
    assert!(out.contains("Status │ All │ lo │ tailscale0"), "{out}");
}

/// Foreground color of a label in the tab bar (the first row).
fn tab_fg(term: &Terminal<TestBackend>, label: &str) -> Color {
    let buf = term.backend().buffer();
    let row: String = (0..buf.area.width)
        .map(|x| buf[(x, 0)].symbol().to_owned())
        .collect();
    let at = row
        .find(label)
        .unwrap_or_else(|| panic!("no {label:?} in {row:?}"));
    buf[(row[..at].chars().count() as u16, 0)].fg
}

#[test]
fn only_the_active_tab_is_highlighted() {
    let mut panel = with_rules(vec![rule("lo", "a")]);
    let mut term = Terminal::new(TestBackend::new(90, 20)).unwrap();
    term.draw(|f| draw(&mut panel, f, f.area())).unwrap();
    assert_eq!(tab_fg(&term, "Status"), palette::accent());
    assert_eq!(tab_fg(&term, "All"), palette::muted());

    open_tab(&mut panel, '2');
    term.draw(|f| draw(&mut panel, f, f.area())).unwrap();
    assert_eq!(tab_fg(&term, "Status"), palette::muted());
    assert_eq!(tab_fg(&term, "All"), palette::accent());
}

#[test]
fn the_all_tab_draws_the_rules_under_their_interface() {
    let mut panel = with_rules(vec![rule("tailscale0", "nixos-fw")]);
    open_tab(&mut panel, '2');
    let out = render_sized(&mut panel, 90, 20);
    for expected in [
        "ip  filter/nixos-fw",
        "tcp:22",
        "jump nixos-fw-accept",
        "16.9 GiB",
    ] {
        assert!(out.contains(expected), "missing {expected:?} in\n{out}");
    }
}

#[test]
fn an_interface_tab_shows_only_its_rules() {
    let mut panel = with_rules(vec![rule("tailscale0", "ts-rule"), rule("lo", "lo-rule")]);
    open_tab(&mut panel, '4'); // Status, All, lo, tailscale0
    let out = render_sized(&mut panel, 90, 20);
    assert!(out.contains("filter/ts-rule"), "{out}");
    assert!(!out.contains("filter/lo-rule"), "{out}");
}

#[test]
fn the_status_tab_shows_the_services_and_no_rules() {
    let mut panel = with_rules(vec![rule("tailscale0", "nixos-fw")]);
    let out = render_sized(&mut panel, 90, 20);
    assert!(out.contains("Active backend: firewall"), "{out}");
    assert!(out.contains("firewall: active"), "{out}");
    assert!(!out.contains("filter/nixos-fw"), "{out}");
}

#[test]
fn the_rules_load_message_is_drawn_while_waiting() {
    let mut panel = FirewallPanel::new();
    panel.on_open();
    assert!(render_sized(&mut panel, 80, 14).contains("Loading rules"));
}

#[test]
fn a_refused_read_says_how_to_try_again() {
    let mut panel = FirewallPanel::new();
    panel.on_open();
    deliver(&mut panel, Message::Rules(Err(RulesFailure::Denied)));
    assert!(render_sized(&mut panel, 100, 14).contains("Press a to try again"));
}

#[test]
fn a_read_that_needs_a_password_says_to_press_a() {
    let mut panel = FirewallPanel::new();
    panel.on_open();
    let failure = RulesFailure::AuthenticationRequired;
    deliver(&mut panel, Message::Rules(Err(failure)));
    assert!(render_sized(&mut panel, 100, 14).contains("Press a to authenticate"));
}

#[test]
fn rules_that_were_never_asked_for_add_nothing_to_the_status_tab() {
    let out = render_sized(&mut FirewallPanel::new(), 100, 14);
    assert!(out.contains("Loading firewall status"), "{out}");
    assert!(!out.contains("rules"), "{out}");
}

#[test]
fn the_rules_notice_shows_on_the_status_tab_while_there_is_no_list() {
    let mut panel = FirewallPanel::new();
    panel.on_open();
    deliver(&mut panel, status());
    let out = render_sized(&mut panel, 100, 14);
    assert!(out.contains("Active backend: firewall"), "{out}");
    assert!(out.contains("Loading rules"), "{out}");
}

// --- scrolling ---

/// 40 rules, each on its own interface and in its own chain (`c00` to `c39`).
fn many_rules() -> Vec<Rule> {
    (0..40)
        .map(|i| rule(&format!("eth{i:02}"), &format!("c{i:02}")))
        .collect()
}

#[test]
fn scrolling_moves_the_content_up_and_the_tab_bar_stays_put() {
    let mut panel = with_rules(many_rules());
    open_tab(&mut panel, '2');
    let top = render_sized(&mut panel, 90, 14);
    assert!(top.contains("filter/c00"), "{top}");

    panel.handle_key(KeyCode::PageDown, Focus::Work);
    let scrolled = render_sized(&mut panel, 90, 14);
    assert!(!scrolled.contains("filter/c00"), "{scrolled}");
    assert!(scrolled.contains("filter/c07"), "{scrolled}");
    assert!(scrolled.contains("Status │ All"), "{scrolled}");
}

#[test]
fn the_scroll_stops_at_the_last_line() {
    let mut panel = with_rules(many_rules());
    open_tab(&mut panel, '2');
    for _ in 0..30 {
        panel.handle_key(KeyCode::PageDown, Focus::Work);
    }
    let out = render_sized(&mut panel, 90, 14);
    assert!(out.contains("filter/c39"), "{out}");
    // 80 rows (a heading and a rule for each of the 40 interfaces) in a 13-line viewport:
    // 14 rows minus the tab bar.
    assert_eq!(panel.scroll.offset(), 80 - 13);
}

#[test]
fn the_panel_draws_itself_through_the_trait() {
    let mut panel = with_rules(vec![rule("lo", "a")]);
    let mut term = Terminal::new(TestBackend::new(90, 8)).unwrap();
    term.draw(|f| PanelView::draw(&mut panel, f, f.area()))
        .unwrap();
    let out = term.backend().to_string();
    assert!(out.contains("Status │ All │ lo"), "{out}");
    assert!(out.contains("Active backend: firewall"), "{out}");
}
