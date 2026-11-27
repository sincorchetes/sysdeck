//! Loading data in the background: results, and when the rules are requested.

use super::*;

// --- background data ---

#[test]
fn the_service_status_starts_loading_and_the_rules_wait_to_be_asked_for() {
    let app = App::new();
    assert_eq!(app.firewall, Load::Loading);
    assert_eq!(app.rules, Load::Idle);
}

#[test]
fn firewall_result_becomes_ready() {
    let status = FirewallStatus {
        services: vec![(Backend::Firewalld, UnitState::Active)],
    };
    let mut app = App::new();
    app.apply(Msg::Firewall(Ok(status.clone())));
    assert_eq!(app.firewall, Load::Ready(status));
}

#[test]
fn firewall_error_becomes_failed() {
    let mut app = App::new();
    app.apply(Msg::Firewall(Err("boom".into())));
    assert_eq!(app.firewall, Load::Failed("boom".into()));
}

#[test]
fn rules_result_becomes_ready() {
    let mut app = App::new();
    app.apply(Msg::Rules(Ok(vec![a_rule()])));
    assert_eq!(app.rules, Load::Ready(vec![a_rule()]));
}

#[test]
fn a_rules_failure_keeps_its_kind() {
    let mut app = App::new();
    app.apply(Msg::Rules(Err(RulesFailure::Denied)));
    assert_eq!(app.rules, Load::Failed(RulesFailure::Denied));
}

// --- loading the rules on demand ---

#[test]
fn other_panels_never_load_the_rules() {
    let mut app = App::new();
    assert_eq!(app.handle_key(KeyCode::Down), None);
    assert_eq!(app.rules, Load::Idle);
    assert_eq!(app.handle_key(KeyCode::Char('r')), None);
    assert_eq!(app.rules, Load::Idle);
}

#[test]
fn the_first_visit_to_the_firewall_panel_loads_the_rules() {
    let mut app = App::new();
    assert_eq!(app.handle_key(KeyCode::Up), Some(Command::LoadRules));
    assert_eq!(app.selected(), Panel::Firewall);
    assert_eq!(app.rules, Load::Loading);
}

#[test]
fn visiting_again_does_not_reload() {
    let mut app = on_firewall();
    app.rules = Load::Ready(vec![a_rule()]);
    app.handle_key(KeyCode::Up);
    assert_eq!(app.handle_key(KeyCode::Down), None);
    assert_eq!(app.rules, Load::Ready(vec![a_rule()]));
}

#[test]
fn a_visit_while_the_first_load_runs_does_not_start_another() {
    let mut app = App::new();
    assert_eq!(app.handle_key(KeyCode::Up), Some(Command::LoadRules));
    app.handle_key(KeyCode::Up);
    assert_eq!(app.handle_key(KeyCode::Down), None);
}

#[test]
fn r_reloads_the_rules_from_the_firewall_panel_whatever_the_focus() {
    for focus_keys in [vec![], vec![KeyCode::Enter]] {
        let mut app = on_firewall();
        app.rules = Load::Ready(vec![a_rule()]);
        press(&mut app, &focus_keys);
        assert_eq!(app.handle_key(KeyCode::Char('r')), Some(Command::LoadRules));
        assert_eq!(app.rules, Load::Loading);
    }
}

#[test]
fn r_while_loading_is_ignored() {
    let mut app = on_firewall();
    app.rules = Load::Loading;
    assert_eq!(app.handle_key(KeyCode::Char('r')), None);
}

#[test]
fn r_retries_after_a_failure() {
    let mut app = on_firewall();
    app.rules = Load::Failed(RulesFailure::Unavailable);
    assert_eq!(app.handle_key(KeyCode::Char('r')), Some(Command::LoadRules));
}
