use super::*;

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
