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

#[test]
fn a_fan_sensor_is_the_fan_of_its_chip_and_number_and_other_sensors_are_not() {
    let mut panel = with_fan();
    assert!(panel.fan().is_none(), "a temperature");
    press(&mut panel, KeyCode::Char('j'));
    assert_eq!(panel.fan().map(|f| f.id.as_str()), Some("nct6775:place:1"));
    press(&mut panel, KeyCode::Char('j'));
    assert!(
        panel.fan().is_none(),
        "a fan of another chip: nothing controls it"
    );
}

#[test]
fn c_on_a_fan_opens_the_box_that_takes_every_key_and_a_speed_is_sent() {
    let mut panel = with_fan();
    press(&mut panel, KeyCode::Char('j'));
    press(&mut panel, KeyCode::Char('c'));
    assert!(panel.captures_text());
    type_text(&mut panel, "60%");
    press(&mut panel, KeyCode::Enter);
    assert!(!panel.captures_text());
    assert_eq!(
        sent(&mut panel),
        [Command::Speed {
            fan: "nct6775:place:1".into(),
            percent: 60
        }]
    );
}

#[test]
fn auto_gives_the_fan_back() {
    let mut panel = with_fan();
    press(&mut panel, KeyCode::Char('j'));
    press(&mut panel, KeyCode::Char('c'));
    type_text(&mut panel, "auto");
    press(&mut panel, KeyCode::Enter);
    assert_eq!(
        sent(&mut panel),
        [Command::Release {
            fan: "nct6775:place:1".into()
        }]
    );
}

#[test]
fn a_speed_out_of_range_or_not_a_number_is_told_and_nothing_is_sent() {
    for bad in ["24", "101", "0", "fast", "-5", "60.5"] {
        let mut panel = with_fan();
        press(&mut panel, KeyCode::Char('j'));
        press(&mut panel, KeyCode::Char('c'));
        type_text(&mut panel, bad);
        press(&mut panel, KeyCode::Enter);
        assert!(sent(&mut panel).is_empty(), "{bad}");
        assert!(
            panel.notice.as_ref().unwrap().0.contains("25 to 100"),
            "{bad}"
        );
    }
}

#[test]
fn c_on_something_that_is_no_fan_to_control_says_so_and_escape_gives_up_the_box() {
    let mut panel = with_fan();
    press(&mut panel, KeyCode::Char('c'));
    assert!(!panel.captures_text());
    assert!(panel.notice.as_ref().unwrap().0.contains("not a fan"));
    press(&mut panel, KeyCode::Char('j'));
    press(&mut panel, KeyCode::Char('c'));
    press(&mut panel, KeyCode::Esc);
    assert!(!panel.captures_text() && sent(&mut panel).is_empty());
}

#[test]
fn the_answer_of_the_job_is_shown_and_a_new_key_clears_it() {
    let mut panel = with_fan();
    panel.apply(Box::new(Message::Done(Ok(()))));
    assert_eq!(panel.notice, Some(("Done".into(), true)));
    panel.apply(Box::new(Message::Done(
        Err("the machine is too hot".into()),
    )));
    assert!(
        !panel.notice.as_ref().unwrap().1 && panel.notice.as_ref().unwrap().0.contains("too hot")
    );
    press(&mut panel, KeyCode::Char('j'));
    assert!(panel.notice.is_none());
}

#[test]
fn a_full_queue_says_so_instead_of_waiting() {
    let mut panel = with_fan();
    press(&mut panel, KeyCode::Char('j'));
    for _ in 0..=QUEUED_COMMANDS {
        press(&mut panel, KeyCode::Char('c'));
        type_text(&mut panel, "auto");
        press(&mut panel, KeyCode::Enter);
    }
    assert_eq!(
        panel.notice.as_ref().unwrap().0,
        "Something is still being done"
    );
}

#[test]
fn the_key_is_in_the_help() {
    let keys: Vec<String> = with_fan()
        .shortcuts()
        .iter()
        .flat_map(|g| g.shortcuts.iter().map(|s| s.keys.to_string()))
        .collect();
    assert!(keys.iter().any(|k| k == "c"));
}

fn open_curve(panel: &mut SensorsPanel) {
    press(panel, KeyCode::Char('j'));
    press(panel, KeyCode::Char('u'));
}

#[test]
fn u_on_a_fan_opens_the_box_and_the_name_of_a_curve_is_sent() {
    let mut panel = with_fan();
    open_curve(&mut panel);
    assert!(panel.captures_text());
    type_text(&mut panel, "Quiet");
    press(&mut panel, KeyCode::Enter);
    assert!(!panel.captures_text());
    assert_eq!(
        sent(&mut panel),
        [Command::Curve {
            fan: "nct6775:place:1".into(),
            preset: "quiet".into()
        }]
    );
}

#[test]
fn auto_in_the_box_of_the_curve_gives_the_fan_back_and_a_name_that_is_not_ours_is_told() {
    let mut panel = with_fan();
    open_curve(&mut panel);
    type_text(&mut panel, "auto");
    press(&mut panel, KeyCode::Enter);
    assert_eq!(
        sent(&mut panel),
        [Command::Release {
            fan: "nct6775:place:1".into()
        }]
    );
    press(&mut panel, KeyCode::Char('u'));
    type_text(&mut panel, "turbo");
    press(&mut panel, KeyCode::Enter);
    assert!(sent(&mut panel).is_empty());
    let notice = panel.notice.clone().unwrap().0;
    assert!(
        notice.contains("quiet") && notice.contains("balanced") && notice.contains("performance"),
        "{notice}"
    );
}

#[test]
fn u_on_something_that_is_no_fan_to_control_says_so_and_escape_gives_up_the_box() {
    let mut panel = with_fan();
    press(&mut panel, KeyCode::Char('u'));
    assert!(!panel.captures_text() && panel.notice.as_ref().unwrap().0.contains("not a fan"));
    open_curve(&mut panel);
    press(&mut panel, KeyCode::Esc);
    assert!(!panel.captures_text() && sent(&mut panel).is_empty());
}

#[test]
fn what_the_job_says_about_the_curves_is_what_the_panel_knows_of_them() {
    let mut panel = with_fan();
    press(&mut panel, KeyCode::Char('j'));
    assert_eq!(panel.curve_of_fan(), None);
    panel.apply(Box::new(Message::Following(vec![(
        "nct6775:place:1".into(),
        "quiet".into(),
    )])));
    assert_eq!(panel.curve_of_fan(), Some("quiet"));
    panel.apply(Box::new(Message::Following(vec![])));
    assert_eq!(panel.curve_of_fan(), None);
}

#[test]
fn the_key_of_the_curve_is_in_the_help() {
    let keys: Vec<String> = with_fan()
        .shortcuts()
        .iter()
        .flat_map(|g| g.shortcuts.iter().map(|s| s.keys.to_string()))
        .collect();
    assert!(keys.iter().any(|k| k == "u"));
}

fn with_card() -> SensorsPanel {
    let mut panel = SensorsPanel::reading(Arc::new(Nothing));
    let card = sysdeck_core::gpu_power::Card {
        id: "0000:03:00.0".into(),
        hwmon: "hwmon7".into(),
        current: Some(200),
        min: 100,
        max: 250,
        default: Some(220),
    };
    panel.apply(Box::new(Message::Snapshot(Snapshot {
        sensors: vec![
            sensor("hwmon7/power1", Kind::Power, 150.0),
            sensor("hwmon9/power1", Kind::Power, 10.0),
            sensor("hwmon7/temp1", Kind::Temperature, 50.0),
        ],
        cards: vec![card],
        ..Snapshot::default()
    })));
    panel
}

#[test]
fn the_power_of_a_card_is_the_card_of_its_chip_and_other_sensors_are_not() {
    let mut panel = with_card();
    assert_eq!(panel.card().map(|c| c.id.as_str()), Some("0000:03:00.0"));
    press(&mut panel, KeyCode::Char('j'));
    assert!(panel.card().is_none(), "the power of another chip");
    press(&mut panel, KeyCode::Char('j'));
    assert!(panel.card().is_none(), "a temperature");
}

#[test]
fn l_opens_the_box_and_watts_inside_the_range_are_sent_and_auto_gives_the_default_back() {
    let mut panel = with_card();
    press(&mut panel, KeyCode::Char('l'));
    assert!(panel.captures_text());
    type_text(&mut panel, "150 W");
    press(&mut panel, KeyCode::Enter);
    assert_eq!(
        sent(&mut panel),
        [Command::Limit {
            card: "0000:03:00.0".into(),
            watts: 150
        }]
    );
    press(&mut panel, KeyCode::Char('l'));
    type_text(&mut panel, "auto");
    press(&mut panel, KeyCode::Enter);
    assert_eq!(
        sent(&mut panel),
        [Command::Unlimit {
            card: "0000:03:00.0".into()
        }]
    );
}

#[test]
fn a_limit_out_of_range_or_not_a_number_is_told_and_nothing_is_sent() {
    for bad in ["99", "251", "-5", "lots"] {
        let mut panel = with_card();
        press(&mut panel, KeyCode::Char('l'));
        type_text(&mut panel, bad);
        press(&mut panel, KeyCode::Enter);
        assert!(sent(&mut panel).is_empty(), "{bad:?}");
        assert!(
            panel
                .notice
                .as_ref()
                .is_some_and(|(m, ok)| !ok && m.contains("100")),
            "{bad:?}"
        );
    }
}

#[test]
fn l_on_something_that_is_no_card_says_so_and_escape_gives_up_the_box() {
    let mut panel = with_card();
    press(&mut panel, KeyCode::Char('j'));
    press(&mut panel, KeyCode::Char('l'));
    assert!(!panel.captures_text());
    assert!(panel.notice.is_some());
    let mut panel = with_card();
    press(&mut panel, KeyCode::Char('l'));
    press(&mut panel, KeyCode::Esc);
    assert!(!panel.captures_text());
    assert!(sent(&mut panel).is_empty());
}

#[test]
fn the_detail_of_a_card_says_what_the_limit_is_and_the_key_is_in_the_help() {
    let panel = with_card();
    let line = panel.limit_line().unwrap();
    assert!(
        line.contains("200 W") && line.contains("100 to 250"),
        "{line}"
    );
    let keys: Vec<String> = panel
        .shortcuts()
        .iter()
        .flat_map(|g| g.shortcuts.iter().map(|s| s.keys.to_string()))
        .collect();
    assert!(keys.iter().any(|k| k == "l"));
}
