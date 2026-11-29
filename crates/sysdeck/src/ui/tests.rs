use crossterm::event::KeyCode;
use ratatui::{Terminal, backend::TestBackend};
use sysdeck_core::{
    dbus::UnitState,
    firewall::{Backend, FirewallStatus},
    netfilter::{Rule, Verdict},
};

use super::*;
use crate::app::{Load, Msg};

fn render_sized(app: &mut App, width: u16, height: u16) -> String {
    let mut term = Terminal::new(TestBackend::new(width, height)).unwrap();
    term.draw(|f| draw(f, app)).unwrap();
    term.backend().to_string()
}

fn render(app: &mut App) -> String {
    render_sized(app, 60, 12)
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

fn firewall_status() -> FirewallStatus {
    FirewallStatus {
        services: vec![(Backend::FirewallService, UnitState::Active)],
    }
}

/// An app on the Firewall panel with its status and some rules loaded.
fn firewall_with_rules(rules: Vec<Rule>) -> App {
    let mut app = App::new();
    app.handle_key(KeyCode::Up); // wraps to Firewall and starts loading the rules
    app.apply(Msg::Firewall(Ok(firewall_status())));
    app.apply(Msg::Rules(Ok(rules)));
    app
}

#[test]
fn lists_all_panels() {
    let out = render(&mut App::new());
    for p in Panel::ALL {
        assert!(out.contains(&*p.title()), "missing {}", p.title());
    }
}

#[test]
fn only_the_selected_row_is_highlighted() {
    let mut term = Terminal::new(TestBackend::new(60, 12)).unwrap();
    term.draw(|f| draw(f, &mut App::new())).unwrap();
    let buf = term.backend().buffer();
    // Items start below the top border; x=3 is inside the sidebar.
    assert_eq!(buf[(3, 1)].bg, palette::SURFACE);
    assert_eq!(buf[(3, 2)].bg, palette::BASE);
}

#[test]
fn firewall_panel_shows_its_state() {
    let mut app = App::new();
    app.prev(); // Bluetooth -> Firewall
    assert!(render(&mut app).contains("Loading firewall status"));
}

#[test]
fn work_area_header_leaves_room_for_wide_icons() {
    let mut app = App::new();
    app.next(); // WiFi
    let header = format!("{}  {}", Panel::Wifi.icon(), Panel::Wifi.title());
    assert!(render(&mut app).contains(&header));
}

#[test]
fn blocks_have_rounded_borders() {
    assert!(render(&mut App::new()).contains('╭'));
}

#[test]
fn work_area_shows_selected_panel() {
    let mut app = App::new();
    app.next();
    assert!(render(&mut app).contains("Not implemented"));
}

// --- the rules list ---

/// Focuses the work area and jumps to a tab by its digit (1 = Status, 2 = All, 3...).
fn open_tab(app: &mut App, digit: char) {
    app.handle_key(KeyCode::Enter);
    app.handle_key(KeyCode::Char(digit));
}

#[test]
fn the_tab_bar_names_status_all_and_every_interface() {
    let mut app = firewall_with_rules(vec![rule("tailscale0", "a"), rule("lo", "b")]);
    let out = render_sized(&mut app, 110, 20);
    assert!(out.contains("Status │ All │ lo │ tailscale0"), "{out}");
}

/// Foreground color of a label in the work area's tab bar (the row under the border).
fn tab_fg(term: &Terminal<TestBackend>, label: &str) -> ratatui::style::Color {
    let buf = term.backend().buffer();
    let row: String = (20..buf.area.width)
        .map(|x| buf[(x, 1)].symbol().to_owned())
        .collect();
    let at = row
        .find(label)
        .unwrap_or_else(|| panic!("no {label:?} in {row:?}"));
    buf[(20 + row[..at].chars().count() as u16, 1)].fg
}

#[test]
fn only_the_active_tab_is_highlighted() {
    let mut app = firewall_with_rules(vec![rule("lo", "a")]);
    let mut term = Terminal::new(TestBackend::new(110, 20)).unwrap();
    term.draw(|f| draw(f, &mut app)).unwrap();
    assert_eq!(tab_fg(&term, "Status"), palette::ACCENT);
    assert_eq!(tab_fg(&term, "All"), palette::MUTED);

    open_tab(&mut app, '2');
    term.draw(|f| draw(f, &mut app)).unwrap();
    assert_eq!(tab_fg(&term, "Status"), palette::MUTED);
    assert_eq!(tab_fg(&term, "All"), palette::ACCENT);
}

#[test]
fn the_all_tab_draws_the_rules_under_their_interface() {
    let mut app = firewall_with_rules(vec![rule("tailscale0", "nixos-fw")]);
    open_tab(&mut app, '2');
    let out = render_sized(&mut app, 110, 20);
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
    let mut app = firewall_with_rules(vec![rule("tailscale0", "ts-rule"), rule("lo", "lo-rule")]);
    open_tab(&mut app, '4'); // Status, All, lo, tailscale0
    let out = render_sized(&mut app, 110, 20);
    assert!(out.contains("filter/ts-rule"), "{out}");
    assert!(!out.contains("filter/lo-rule"), "{out}");
}

#[test]
fn the_status_tab_shows_the_services_and_no_rules() {
    let mut app = firewall_with_rules(vec![rule("tailscale0", "nixos-fw")]);
    let out = render_sized(&mut app, 110, 20);
    assert!(out.contains("Active backend: firewall"), "{out}");
    assert!(out.contains("firewall: active"), "{out}");
    assert!(!out.contains("filter/nixos-fw"), "{out}");
}

#[test]
fn the_rules_load_message_is_drawn_while_waiting() {
    let mut app = App::new();
    app.handle_key(KeyCode::Up);
    assert!(render_sized(&mut app, 80, 16).contains("Loading rules"));
}

#[test]
fn a_denied_read_explains_who_may_read_the_rules() {
    let mut app = App::new();
    app.handle_key(KeyCode::Up);
    app.apply(Msg::Rules(Err(crate::app::RulesFailure::Denied)));
    assert!(render_sized(&mut app, 100, 16).contains("wheel"));
}

#[test]
fn other_panels_do_not_show_the_rules() {
    let mut app = firewall_with_rules(vec![rule("tailscale0", "nixos-fw")]);
    app.prev(); // Firewall -> Audio
    assert!(!render_sized(&mut app, 110, 20).contains("tailscale0"));
}

// --- scrolling and focus ---

/// 40 rules, each on its own interface and in its own chain (`c00` to `c39`).
fn many_rules() -> Vec<Rule> {
    (0..40)
        .map(|i| rule(&format!("eth{i:02}"), &format!("c{i:02}")))
        .collect()
}

#[test]
fn scrolling_moves_the_content_up() {
    let mut app = firewall_with_rules(many_rules());
    open_tab(&mut app, '2');
    let top = render_sized(&mut app, 110, 16);
    assert!(top.contains("filter/c00"), "{top}");

    app.handle_key(KeyCode::PageDown);
    let scrolled = render_sized(&mut app, 110, 16);
    assert!(!scrolled.contains("filter/c00"), "{scrolled}");
    assert!(scrolled.contains("filter/c07"), "{scrolled}");
    // The tab bar stays put while the content scrolls.
    assert!(scrolled.contains("Status │ All"), "{scrolled}");
}

#[test]
fn the_scroll_stops_at_the_last_line() {
    let mut app = firewall_with_rules(many_rules());
    open_tab(&mut app, '2');
    for _ in 0..30 {
        app.handle_key(KeyCode::PageDown);
    }
    let out = render_sized(&mut app, 110, 16);
    assert!(out.contains("filter/c39"), "{out}");
    // 80 rows (a heading and a rule for each of the 40 interfaces), in a 13-line viewport:
    // 16 terminal rows minus the two borders and the tab bar.
    assert_eq!(app.scroll(), 80 - 13);
}

#[test]
fn the_focused_block_gets_the_accent_border() {
    let mut app = App::new();
    let mut term = Terminal::new(TestBackend::new(60, 12)).unwrap();
    term.draw(|f| draw(f, &mut app)).unwrap();
    // (0, 0) is the sidebar's corner and (20, 0) the work area's.
    assert_eq!(term.backend().buffer()[(0, 0)].fg, palette::ACCENT);
    assert_eq!(term.backend().buffer()[(20, 0)].fg, palette::MUTED);

    app.handle_key(KeyCode::Enter);
    term.draw(|f| draw(f, &mut app)).unwrap();
    assert_eq!(term.backend().buffer()[(0, 0)].fg, palette::MUTED);
    assert_eq!(term.backend().buffer()[(20, 0)].fg, palette::ACCENT);
}

#[test]
fn the_help_line_follows_the_focus() {
    let mut app = App::new();
    assert!(render_sized(&mut app, 100, 12).contains("Enter/l: open"));
    app.handle_key(KeyCode::Enter);
    let work = render_sized(&mut app, 100, 12);
    assert!(work.contains("r: refresh"), "{work}");
    assert!(!work.contains("Enter/l: open"));
}

#[test]
fn rules_that_were_never_asked_for_add_nothing_to_the_status_tab() {
    let mut app = App::new();
    app.prev();
    app.rules = Load::Idle;
    let out = render_sized(&mut app, 100, 16);
    assert!(out.contains("Loading firewall status"), "{out}");
    assert!(!out.contains("rules"), "{out}");
}

#[test]
fn the_rules_notice_shows_on_the_status_tab_while_there_is_no_list() {
    let mut app = App::new();
    app.handle_key(KeyCode::Up); // starts loading the rules
    app.apply(Msg::Firewall(Ok(firewall_status())));
    let out = render_sized(&mut app, 100, 16);
    assert!(out.contains("Active backend: firewall"), "{out}");
    assert!(out.contains("Loading rules"), "{out}");
}
