use super::*;

fn with_system(active: Option<SystemProfile>, on_battery: bool) -> PowerPanel {
    let mut panel = PowerPanel::new();
    let mut snapshot = snapshot("balanced");
    snapshot.system = Some(crate::model::System {
        machine: crate::model::Machine::Laptop,
        governor: None,
        on_battery,
        active,
        profiles: SystemProfile::ALL
            .iter()
            .map(|p| {
                let why = (on_battery && *p == SystemProfile::FullPerformance)
                    .then_some(Refusal::NeedsMains);
                (*p, why)
            })
            .collect(),
        savings: vec![],
        charge: None,
    });
    panel.apply(Box::new(Message::Snapshot(Ok(snapshot))));
    panel
}

#[test]
fn the_system_profiles_follow_the_ones_of_the_daemon_in_one_list() {
    let panel = with_system(None, false);
    let rows = panel.rows();
    assert_eq!(rows.len(), 3 + 4);
    assert_eq!(rows[3], Row::System(SystemProfile::FullPerformance));
    assert_eq!(rows[6], Row::System(SystemProfile::PowerSave));
}

#[test]
fn enter_on_a_system_profile_asks_sysdeck_powerd_and_does_nothing_on_the_one_in_use() {
    let mut panel = with_system(Some(SystemProfile::Balanced), false);
    press(&mut panel, KeyCode::End);
    press(&mut panel, KeyCode::Enter);
    assert_eq!(
        sent(&mut panel),
        [Command::ApplySystem(SystemProfile::PowerSave)]
    );
    press(&mut panel, KeyCode::Up);
    press(&mut panel, KeyCode::Enter);
    assert!(sent(&mut panel).is_empty(), "balanced is in use");
}

#[test]
fn full_performance_on_a_laptop_on_battery_is_refused_here_with_the_reason() {
    let mut panel = with_system(None, true);
    for _ in 0..2 {
        press(&mut panel, KeyCode::Down);
    }
    press(&mut panel, KeyCode::Enter);
    assert!(sent(&mut panel).is_empty());
    assert!(panel.notice.as_deref().unwrap().contains("mains"));
}

#[test]
fn a_click_on_a_system_row_applies_it() {
    let mut panel = with_system(None, false);
    panel.columns = (0, 100);
    panel.hits = vec![(9, Row::System(SystemProfile::Performance))];
    panel.handle_mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: 3,
        row: 9,
        modifiers: crossterm::event::KeyModifiers::NONE,
    });
    assert_eq!(
        sent(&mut panel),
        [Command::ApplySystem(SystemProfile::Performance)]
    );
}
