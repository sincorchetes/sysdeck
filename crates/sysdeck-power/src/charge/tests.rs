use crossterm::event::KeyCode;
use sysdeck_panel::{Focus, PanelView};

use super::*;
use crate::{
    job::Message,
    model::{ChargeControl, Machine, Profile, Snapshot, System, SystemProfile},
    panel::Row,
};

fn laptop(charge: Option<ChargeControl>) -> PowerPanel {
    let snapshot = Snapshot {
        profiles: vec![Profile {
            name: "balanced".into(),
            driver: "d".into(),
        }],
        active: "balanced".into(),
        degraded: None,
        holds: vec![],
        battery_aware: None,
        scheduler: None,
        supply: None,
        system: Some(System {
            machine: Machine::Laptop,
            governor: None,
            on_battery: false,
            active: None,
            profiles: SystemProfile::ALL.iter().map(|p| (*p, None)).collect(),
            savings: vec![],
            charge,
        }),
    };
    let mut panel = PowerPanel::new();
    panel.apply(Box::new(Message::Snapshot(Ok(snapshot))));
    panel
}

fn charge(active: Option<ChargeMode>) -> Option<ChargeControl> {
    Some(ChargeControl {
        modes: vec![ChargeMode::Full, ChargeMode::Limit80, ChargeMode::Bypass],
        active,
    })
}

fn press(panel: &mut PowerPanel, code: KeyCode) {
    assert!(panel.handle_key(code, Focus::Work).is_empty());
}

fn sent(panel: &mut PowerPanel) -> Vec<Command> {
    std::iter::from_fn(|| panel.waiting.as_mut()?.try_recv().ok()).collect()
}

#[test]
fn the_ways_of_charging_are_rows_after_the_profiles() {
    let panel = laptop(charge(Some(ChargeMode::Full)));
    let rows = panel.rows();
    assert_eq!(rows.len(), 1 + 4 + 3);
    assert_eq!(rows[5], Row::Charge(ChargeMode::Full));
    assert_eq!(rows[7], Row::Charge(ChargeMode::Bypass));
}

#[test]
fn enter_chooses_the_way_under_the_cursor_and_does_nothing_on_the_one_in_use() {
    let mut panel = laptop(charge(Some(ChargeMode::Full)));
    press(&mut panel, KeyCode::End);
    press(&mut panel, KeyCode::Enter);
    assert_eq!(sent(&mut panel), [Command::SetCharge(ChargeMode::Bypass)]);
    press(&mut panel, KeyCode::Char('k'));
    press(&mut panel, KeyCode::Char('k'));
    press(&mut panel, KeyCode::Enter);
    assert!(sent(&mut panel).is_empty(), "Full is the one in use");
}

#[test]
fn a_mixed_state_lets_any_way_be_chosen() {
    let mut panel = laptop(charge(None));
    press(&mut panel, KeyCode::End);
    press(&mut panel, KeyCode::Char('k'));
    press(&mut panel, KeyCode::Enter);
    assert_eq!(sent(&mut panel), [Command::SetCharge(ChargeMode::Limit80)]);
}

#[test]
fn a_machine_that_cannot_control_the_charge_has_no_such_rows() {
    let panel = laptop(None);
    assert!(panel.rows().iter().all(|r| !matches!(r, Row::Charge(_))));
}

#[test]
fn choosing_a_way_of_charging_is_followed_by_a_reading() {
    assert!(Command::SetCharge(ChargeMode::Limit80).rereads());
}
