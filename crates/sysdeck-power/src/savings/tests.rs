use crossterm::event::KeyCode;
use sysdeck_panel::{Focus, PanelView};

use super::*;
use crate::{
    job::Message,
    model::{Machine, Profile, Snapshot, System, SystemProfile},
    panel::Row,
};

fn laptop(savings: Vec<(Saving, SavingState)>) -> PowerPanel {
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
            on_battery: true,
            active: None,
            profiles: SystemProfile::ALL.iter().map(|p| (*p, None)).collect(),
            savings,
            charge: None,
        }),
    };
    let mut panel = PowerPanel::new();
    panel.apply(Box::new(Message::Snapshot(Ok(snapshot))));
    panel
}

fn press(panel: &mut PowerPanel, code: KeyCode) {
    assert!(panel.handle_key(code, Focus::Work).is_empty());
}

fn sent(panel: &mut PowerPanel) -> Vec<Command> {
    std::iter::from_fn(|| panel.waiting.as_mut()?.try_recv().ok()).collect()
}

#[test]
fn the_savings_are_rows_after_the_system_profiles() {
    let panel = laptop(vec![
        (Saving::UsbAutosuspend, SavingState::Off),
        (Saving::SataLinkPower, SavingState::On),
    ]);
    let rows = panel.rows();
    assert_eq!(rows.len(), 1 + 4 + 2);
    assert_eq!(rows[5], Row::Saving(Saving::UsbAutosuspend));
    assert_eq!(rows[6], Row::Saving(Saving::SataLinkPower));
}

#[test]
fn enter_switches_a_saving_on_when_it_is_off_or_only_partly_on_and_off_when_on() {
    for (state, wanted) in [
        (SavingState::Off, true),
        (SavingState::Mixed, true),
        (SavingState::On, false),
    ] {
        let mut panel = laptop(vec![(Saving::UsbAutosuspend, state)]);
        press(&mut panel, KeyCode::End);
        press(&mut panel, KeyCode::Enter);
        assert_eq!(
            sent(&mut panel),
            [Command::SetSaving {
                saving: Saving::UsbAutosuspend,
                on: wanted
            }],
            "{state:?}"
        );
    }
}

#[test]
fn a_machine_with_no_savings_has_no_such_rows() {
    let panel = laptop(vec![]);
    assert!(panel.rows().iter().all(|r| !matches!(r, Row::Saving(_))));
}
