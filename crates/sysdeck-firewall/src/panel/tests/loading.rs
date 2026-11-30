//! Loading data in the background: results, and when the rules are requested.

use sysdeck_core::{dbus::UnitState, firewall::Backend};

use super::*;

#[test]
fn the_service_status_starts_loading_and_the_rules_wait_to_be_asked_for() {
    let panel = FirewallPanel::new();
    assert_eq!(panel.status, Load::Loading);
    assert_eq!(panel.rules, Load::Idle);
}

#[test]
fn starting_the_program_starts_the_status_watcher_only() {
    let mut panel = FirewallPanel::new();
    let jobs = panel.on_start();
    assert_eq!(jobs.len(), 1);
    assert_eq!(jobs[0].panel(), "firewall");
    assert_eq!(panel.rules, Load::Idle);
}

#[test]
fn a_status_result_becomes_ready() {
    let status = FirewallStatus {
        services: vec![(Backend::Firewalld, UnitState::Active)],
    };
    let mut panel = FirewallPanel::new();
    deliver(&mut panel, Message::Status(Ok(status.clone())));
    assert_eq!(panel.status, Load::Ready(status));
}

#[test]
fn a_status_error_becomes_failed() {
    let mut panel = FirewallPanel::new();
    deliver(&mut panel, Message::Status(Err("boom".into())));
    assert_eq!(panel.status, Load::Failed("boom".into()));
}

#[test]
fn a_rules_result_becomes_ready() {
    let mut panel = FirewallPanel::new();
    deliver(&mut panel, Message::Rules(Ok(vec![a_rule()])));
    assert_eq!(panel.rules, Load::Ready(vec![a_rule()]));
}

#[test]
fn a_rules_failure_keeps_its_kind() {
    let mut panel = FirewallPanel::new();
    deliver(&mut panel, Message::Rules(Err(RulesFailure::Denied)));
    assert_eq!(panel.rules, Load::Failed(RulesFailure::Denied));
}

#[test]
fn a_message_of_another_type_is_ignored() {
    let mut panel = FirewallPanel::new();
    panel.apply(Box::new(42_u32));
    assert_eq!(panel.status, Load::Loading);
    assert_eq!(panel.rules, Load::Idle);
}

// --- loading the rules on demand ---

#[test]
fn the_first_visit_loads_the_rules() {
    let mut panel = FirewallPanel::new();
    let jobs = panel.on_open();
    assert_eq!(jobs.len(), 1);
    assert_eq!(panel.rules, Load::Loading);
}

#[test]
fn opening_again_does_not_reload_loaded_rules() {
    let mut panel = FirewallPanel::new();
    panel.rules = Load::Ready(vec![a_rule()]);
    assert!(panel.on_open().is_empty());
    assert_eq!(panel.rules, Load::Ready(vec![a_rule()]));
}

#[test]
fn opening_while_the_first_load_runs_does_not_start_another() {
    let mut panel = FirewallPanel::new();
    panel.on_open();
    assert!(panel.on_open().is_empty());
}

#[test]
fn r_reloads_the_rules_whatever_the_focus() {
    for focus in [Focus::Sidebar, Focus::Work] {
        let mut panel = FirewallPanel::new();
        panel.rules = Load::Ready(vec![a_rule()]);
        let jobs = panel.handle_key(KeyCode::Char('r'), focus);
        assert_eq!(jobs.len(), 1, "{focus:?}");
        assert_eq!(panel.rules, Load::Loading, "{focus:?}");
    }
}

#[test]
fn r_while_loading_is_ignored() {
    let mut panel = FirewallPanel::new();
    panel.rules = Load::Loading;
    assert!(panel.handle_key(KeyCode::Char('r'), Focus::Work).is_empty());
}

#[test]
fn r_retries_after_a_failure() {
    let mut panel = FirewallPanel::new();
    panel.rules = Load::Failed(RulesFailure::Unavailable);
    assert_eq!(panel.handle_key(KeyCode::Char('r'), Focus::Work).len(), 1);
}

#[test]
fn a_reads_the_rules_again_so_that_polkit_can_ask_for_a_password() {
    for state in [
        Load::Failed(RulesFailure::AuthenticationRequired),
        Load::Failed(RulesFailure::Denied),
        Load::Ready(vec![a_rule()]),
    ] {
        let mut panel = FirewallPanel::new();
        panel.rules = state;
        let jobs = panel.handle_key(KeyCode::Char('a'), Focus::Work);
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].panel(), "firewall");
        assert_eq!(panel.rules, Load::Loading);
    }
}

#[test]
fn a_does_nothing_from_the_sidebar_so_a_stray_key_never_opens_a_prompt() {
    let mut panel = FirewallPanel::new();
    panel.rules = Load::Failed(RulesFailure::AuthenticationRequired);
    assert!(
        panel
            .handle_key(KeyCode::Char('a'), Focus::Sidebar)
            .is_empty()
    );
    assert_eq!(
        panel.rules,
        Load::Failed(RulesFailure::AuthenticationRequired)
    );
}

#[test]
fn a_while_loading_is_ignored() {
    let mut panel = FirewallPanel::new();
    panel.rules = Load::Loading;
    assert!(panel.handle_key(KeyCode::Char('a'), Focus::Work).is_empty());
}

#[test]
fn the_help_mentions_the_key_that_authenticates() {
    assert!(FirewallPanel::new().help().contains("a: authenticate"));
}
