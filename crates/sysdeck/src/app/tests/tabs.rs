//! The Firewall panel's tabs.

use super::*;

fn rule(iif: Option<&str>) -> Rule {
    Rule {
        iif: iif.map(Into::into),
        ..a_rule()
    }
}

/// An app on the Firewall panel, work area focused, with rules on `lo`, `tailscale0`
/// and no interface: tabs are Status, All, lo, tailscale0, any (indexes 0 to 4).
fn with_tabs() -> App {
    let mut app = on_firewall();
    app.apply(Msg::Rules(Ok(vec![
        rule(Some("tailscale0")),
        rule(None),
        rule(Some("lo")),
    ])));
    app.handle_key(KeyCode::Enter);
    app
}

#[test]
fn before_the_rules_arrive_there_is_only_the_status_tab() {
    let app = on_firewall();
    assert_eq!(app.tabs(), [Tab::Status]);
    assert_eq!(app.active_tab(), Tab::Status);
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
    let mut app = with_tabs();
    app.handle_key(KeyCode::Tab);
    assert_eq!(app.active_tab(), Tab::All);
    app.handle_key(KeyCode::Tab);
    assert_eq!(app.active_tab(), Tab::Interface(Some("lo".into())));
    app.handle_key(KeyCode::BackTab);
    assert_eq!(app.active_tab(), Tab::All);
    app.handle_key(KeyCode::BackTab);
    app.handle_key(KeyCode::BackTab);
    assert_eq!(app.active_tab(), Tab::Interface(None), "wraps to the last");
    app.handle_key(KeyCode::Tab);
    assert_eq!(app.active_tab(), Tab::Status, "wraps to the first");
}

#[test]
fn digits_jump_to_the_numbered_tab() {
    let mut app = with_tabs();
    app.handle_key(KeyCode::Char('4'));
    assert_eq!(app.active_tab(), Tab::Interface(Some("tailscale0".into())));
    app.handle_key(KeyCode::Char('1'));
    assert_eq!(app.active_tab(), Tab::Status);
}

#[test]
fn a_digit_without_a_tab_is_ignored() {
    let mut app = with_tabs();
    app.handle_key(KeyCode::Char('3'));
    app.handle_key(KeyCode::Char('9'));
    assert_eq!(app.active_tab(), Tab::Interface(Some("lo".into())));
    app.handle_key(KeyCode::Char('0'));
    assert_eq!(app.active_tab(), Tab::Interface(Some("lo".into())));
}

#[test]
fn with_only_the_status_tab_the_keys_change_nothing() {
    let mut app = on_firewall();
    app.handle_key(KeyCode::Enter);
    press(
        &mut app,
        &[KeyCode::Tab, KeyCode::BackTab, KeyCode::Char('2')],
    );
    assert_eq!(app.active_tab(), Tab::Status);
}

#[test]
fn the_tab_keys_do_nothing_from_the_sidebar_or_on_other_panels() {
    let mut app = on_firewall();
    app.apply(Msg::Rules(Ok(vec![rule(Some("lo"))])));
    app.handle_key(KeyCode::Tab); // sidebar focus
    assert_eq!(app.active_tab(), Tab::Status);

    // Each key on its own, on a panel that is not the Firewall one.
    for key in [KeyCode::Tab, KeyCode::BackTab, KeyCode::Char('2')] {
        let mut other = App::new();
        other.apply(Msg::Rules(Ok(vec![rule(Some("lo"))])));
        other.handle_key(KeyCode::Enter);
        other.handle_key(key);
        assert_eq!(other.active_tab(), Tab::Status, "{key:?}");
    }
}

#[test]
fn switching_tab_scrolls_back_to_the_top() {
    let mut app = with_tabs();
    app.handle_key(KeyCode::PageDown);
    app.handle_key(KeyCode::Tab);
    assert_eq!(app.scroll(), 0);
    app.handle_key(KeyCode::PageDown);
    app.handle_key(KeyCode::Char('1'));
    assert_eq!(app.scroll(), 0);
}

#[test]
fn the_chosen_tab_survives_a_reload_of_the_rules() {
    let mut app = with_tabs();
    app.handle_key(KeyCode::Char('4')); // tailscale0
    app.handle_key(KeyCode::Char('r'));
    assert_eq!(app.rules, Load::Loading);
    assert_eq!(
        app.active_tab(),
        Tab::Status,
        "only Status exists while loading"
    );

    app.apply(Msg::Rules(Ok(vec![
        rule(Some("tailscale0")),
        rule(Some("lo")),
    ])));
    assert_eq!(app.active_tab(), Tab::Interface(Some("tailscale0".into())));
}

#[test]
fn a_tab_that_disappears_falls_back_to_status() {
    let mut app = with_tabs();
    app.handle_key(KeyCode::Char('4')); // tailscale0
    app.apply(Msg::Rules(Ok(vec![rule(Some("lo"))])));
    assert_eq!(app.active_tab(), Tab::Status);
}
