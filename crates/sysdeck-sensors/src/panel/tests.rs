use super::*;

struct Nothing;

impl Source for Nothing {
    fn read(&self) -> Snapshot {
        Snapshot::default()
    }
}

fn sensor(id: &str, kind: Kind, value: f64) -> Sensor {
    Sensor {
        id: id.into(),
        chip: "c".into(),
        label: id.into(),
        kind,
        value,
        high: None,
        critical: None,
    }
}

fn panel() -> SensorsPanel {
    let mut panel = SensorsPanel::reading(Arc::new(Nothing));
    let sensors = vec![
        sensor("t1", Kind::Temperature, 40.0),
        sensor("t2", Kind::Temperature, 50.0),
        sensor("f1", Kind::Fan, 1200.0),
    ];
    panel.apply(Box::new(Message::Snapshot(Snapshot {
        sensors,
        scheduler: None,
        sleeping: vec![],
        cards: vec![],
        fans: vec![],
    })));
    panel
}

fn press(panel: &mut SensorsPanel, code: KeyCode) {
    assert!(panel.handle_key(code, Focus::Work).is_empty());
}

fn id(panel: &SensorsPanel) -> String {
    panel.current().map(|s| s.id.clone()).unwrap_or_default()
}

#[test]
fn the_cursor_moves_by_one_a_page_and_to_the_ends_and_stops_at_both() {
    let mut panel = panel();
    press(&mut panel, KeyCode::Char('j'));
    assert_eq!(id(&panel), "t2");
    press(&mut panel, KeyCode::PageDown);
    assert_eq!(id(&panel), "f1");
    press(&mut panel, KeyCode::Home);
    assert_eq!(id(&panel), "t1");
    press(&mut panel, KeyCode::Up);
    assert_eq!(id(&panel), "t1");
    press(&mut panel, KeyCode::End);
    assert_eq!(id(&panel), "f1");
}

#[test]
fn f_goes_through_the_kinds_and_back_to_all() {
    let mut panel = panel();
    press(&mut panel, KeyCode::Char('f'));
    assert_eq!(panel.filter, Some(Kind::Temperature));
    assert_eq!(panel.visible().len(), 2);
    press(&mut panel, KeyCode::Char('f'));
    assert_eq!(panel.filter, Some(Kind::Fan));
    assert_eq!(id(&panel), "f1");
    for _ in 0..Kind::ALL.len() - 2 {
        press(&mut panel, KeyCode::Char('f'));
    }
    assert_eq!(panel.filter, Some(Kind::Load));
    press(&mut panel, KeyCode::Char('f'));
    assert_eq!(panel.filter, None);
}

#[test]
fn the_cursor_stays_on_its_sensor_when_new_readings_come() {
    let mut panel = panel();
    press(&mut panel, KeyCode::Char('j'));
    let sensors = vec![
        sensor("t0", Kind::Temperature, 1.0),
        sensor("t1", Kind::Temperature, 2.0),
        sensor("t2", Kind::Temperature, 3.0),
    ];
    panel.apply(Box::new(Message::Snapshot(Snapshot {
        sensors,
        scheduler: None,
        sleeping: vec![],
        cards: vec![],
        fans: vec![],
    })));
    assert_eq!(id(&panel), "t2");
}

#[test]
fn while_paused_new_readings_are_dropped_and_the_graphs_stand_still() {
    let mut panel = panel();
    press(&mut panel, KeyCode::Char('p'));
    panel.apply(Box::new(Message::Snapshot(Snapshot {
        sensors: vec![sensor("t1", Kind::Temperature, 99.0)],
        scheduler: None,
        sleeping: vec![],
        cards: vec![],
        fans: vec![],
    })));
    assert_eq!(panel.visible().len(), 3);
    assert_eq!(panel.history.series("t1"), [40.0]);
    press(&mut panel, KeyCode::Char('p'));
    panel.apply(Box::new(Message::Snapshot(Snapshot {
        sensors: vec![sensor("t1", Kind::Temperature, 99.0)],
        scheduler: None,
        sleeping: vec![],
        cards: vec![],
        fans: vec![],
    })));
    assert_eq!(panel.visible().len(), 1);
}

#[test]
fn nothing_is_read_until_the_panel_is_opened_and_one_job_starts() {
    let mut panel = SensorsPanel::reading(Arc::new(Nothing));
    assert!(panel.snapshot.is_none());
    assert_eq!(panel.on_open().len(), 1);
    assert!(panel.on_open().is_empty());
}

#[test]
fn keys_from_the_module_list_the_wheel_and_foreign_messages() {
    let mut panel = panel();
    assert!(
        panel
            .handle_key(KeyCode::Char('j'), Focus::Sidebar)
            .is_empty()
    );
    assert_eq!(id(&panel), "t1");
    let wheel = |kind| MouseEvent {
        kind,
        column: 1,
        row: 1,
        modifiers: crossterm::event::KeyModifiers::NONE,
    };
    panel.handle_mouse(wheel(MouseEventKind::ScrollDown));
    assert_eq!(id(&panel), "f1");
    panel.apply(Box::new(5_u8));
    assert_eq!(panel.visible().len(), 3);
}

#[test]
fn the_keys_are_in_the_help() {
    let keys: Vec<String> = panel()
        .shortcuts()
        .iter()
        .flat_map(|g| g.shortcuts.iter().map(|s| s.keys.to_string()))
        .collect();
    for wanted in ["j/k", "f", "p"] {
        assert!(keys.iter().any(|k| k == wanted), "{wanted}");
    }
}

fn with_fan() -> SensorsPanel {
    let mut panel = SensorsPanel::reading(Arc::new(Nothing));
    let fan = |hwmon: &str, index| sysdeck_core::fan::Fan {
        id: format!("nct6775:place:{index}"),
        chip: "nct6775".into(),
        hwmon: hwmon.into(),
        index,
        rpm: Some(900),
        enable: Some(5),
        percent: Some(50),
    };
    let sensors = vec![
        sensor("hwmon3/temp1", Kind::Temperature, 40.0),
        sensor("hwmon3/fan1", Kind::Fan, 900.0),
        sensor("hwmon9/fan1", Kind::Fan, 1000.0),
    ];
    panel.apply(Box::new(Message::Snapshot(Snapshot {
        sensors,
        fans: vec![fan("hwmon3", 1)],
        scheduler: None,
        sleeping: vec![],
        cards: vec![],
    })));
    panel
}

fn type_text(panel: &mut SensorsPanel, text: &str) {
    for c in text.chars() {
        press(panel, KeyCode::Char(c));
    }
}

fn sent(panel: &mut SensorsPanel) -> Vec<Command> {
    std::iter::from_fn(|| panel.waiting.as_mut()?.try_recv().ok()).collect()
}

mod curve;
mod fan;
mod limit;
