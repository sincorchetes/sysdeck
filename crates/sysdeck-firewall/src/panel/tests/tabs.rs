//! The Firewall panel's tabs, and the scrolling that goes with them.

use super::*;

fn rule(iif: Option<&str>) -> Rule {
    Rule {
        iif: iif.map(Into::into),
        ..a_rule()
    }
}

/// A panel with rules on `lo`, `tailscale0` and no interface: tabs are Status, All, lo,
/// tailscale0, any (indexes 0 to 4).
fn with_tabs() -> FirewallPanel {
    let mut panel = FirewallPanel::new();
    deliver(
        &mut panel,
        Message::Rules(Ok(vec![
            rule(Some("tailscale0")),
            rule(None),
            rule(Some("lo")),
        ])),
    );
    panel
}

fn work(panel: &mut FirewallPanel, codes: &[KeyCode]) {
    press(panel, Focus::Work, codes);
}

#[test]
fn before_the_rules_arrive_there_is_only_the_status_tab() {
    let panel = FirewallPanel::new();
    assert_eq!(panel.tabs(), [Tab::Status]);
    assert_eq!(panel.active_tab(), Tab::Status);
}

#[test]
fn loaded_rules_add_all_and_one_tab_per_interface() {
    assert_eq!(
        with_tabs().tabs(),
        [
            Tab::Status,
            Tab::All,
            Tab::Interface(Some("lo".into())),
            Tab::Interface(Some("tailscale0".into())),
            Tab::Interface(None),
        ]
    );
}

#[test]
fn tab_and_backtab_cycle_through_the_tabs_and_wrap() {
    let mut panel = with_tabs();
    work(&mut panel, &[KeyCode::Tab]);
    assert_eq!(panel.active_tab(), Tab::All);
    work(&mut panel, &[KeyCode::Tab]);
    assert_eq!(panel.active_tab(), Tab::Interface(Some("lo".into())));
    work(&mut panel, &[KeyCode::BackTab]);
    assert_eq!(panel.active_tab(), Tab::All);
    work(&mut panel, &[KeyCode::BackTab, KeyCode::BackTab]);
    assert_eq!(
        panel.active_tab(),
        Tab::Interface(None),
        "wraps to the last"
    );
    work(&mut panel, &[KeyCode::Tab]);
    assert_eq!(panel.active_tab(), Tab::Status, "wraps to the first");
}

#[test]
fn digits_jump_to_the_numbered_tab() {
    let mut panel = with_tabs();
    work(&mut panel, &[KeyCode::Char('4')]);
    assert_eq!(
        panel.active_tab(),
        Tab::Interface(Some("tailscale0".into()))
    );
    work(&mut panel, &[KeyCode::Char('1')]);
    assert_eq!(panel.active_tab(), Tab::Status);
}

#[test]
fn a_digit_without_a_tab_is_ignored() {
    let mut panel = with_tabs();
    work(&mut panel, &[KeyCode::Char('3'), KeyCode::Char('9')]);
    assert_eq!(panel.active_tab(), Tab::Interface(Some("lo".into())));
    work(&mut panel, &[KeyCode::Char('0')]);
    assert_eq!(panel.active_tab(), Tab::Interface(Some("lo".into())));
}

#[test]
fn with_only_the_status_tab_the_keys_change_nothing() {
    let mut panel = FirewallPanel::new();
    work(
        &mut panel,
        &[KeyCode::Tab, KeyCode::BackTab, KeyCode::Char('2')],
    );
    assert_eq!(panel.active_tab(), Tab::Status);
}

#[test]
fn the_tab_keys_do_nothing_while_the_sidebar_has_the_focus() {
    for key in [KeyCode::Tab, KeyCode::BackTab, KeyCode::Char('2')] {
        let mut panel = with_tabs();
        panel.handle_key(key, Focus::Sidebar);
        assert_eq!(panel.active_tab(), Tab::Status, "{key:?}");
    }
}

// --- scrolling ---

#[test]
fn the_scroll_keys_scroll_only_with_the_work_area_focused() {
    let mut panel = with_tabs();
    press(
        &mut panel,
        Focus::Sidebar,
        &[KeyCode::Down, KeyCode::PageDown],
    );
    assert_eq!(panel.scroll.offset(), 0);
    work(
        &mut panel,
        &[KeyCode::Down, KeyCode::Char('j'), KeyCode::PageDown],
    );
    assert_eq!(panel.scroll.offset(), 12);
    work(&mut panel, &[KeyCode::Up, KeyCode::PageUp]);
    assert_eq!(panel.scroll.offset(), 1);
}

#[test]
fn switching_tab_scrolls_back_to_the_top() {
    let mut panel = with_tabs();
    work(&mut panel, &[KeyCode::PageDown, KeyCode::Tab]);
    assert_eq!(panel.scroll.offset(), 0);
    work(&mut panel, &[KeyCode::PageDown, KeyCode::Char('1')]);
    assert_eq!(panel.scroll.offset(), 0);
}

// --- surviving a reload ---

#[test]
fn the_chosen_tab_survives_a_reload_of_the_rules() {
    let mut panel = with_tabs();
    work(&mut panel, &[KeyCode::Char('4'), KeyCode::Char('r')]); // tailscale0, reload
    assert_eq!(panel.rules, Load::Loading);
    assert_eq!(
        panel.active_tab(),
        Tab::Status,
        "only Status exists while loading"
    );

    deliver(
        &mut panel,
        Message::Rules(Ok(vec![rule(Some("tailscale0")), rule(Some("lo"))])),
    );
    assert_eq!(
        panel.active_tab(),
        Tab::Interface(Some("tailscale0".into()))
    );
}

#[test]
fn a_tab_that_disappears_falls_back_to_status() {
    let mut panel = with_tabs();
    work(&mut panel, &[KeyCode::Char('4')]); // tailscale0
    deliver(&mut panel, Message::Rules(Ok(vec![rule(Some("lo"))])));
    assert_eq!(panel.active_tab(), Tab::Status);
}
