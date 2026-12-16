use std::sync::Arc;

use ratatui::{Terminal, backend::TestBackend};
use sysdeck_panel::PanelView;

use super::*;
use crate::{job::Message, model::Snapshot, sysfs::Source};

struct Nothing;

impl Source for Nothing {
    fn read(&self) -> Snapshot {
        Snapshot::default()
    }
}

fn sensor(chip: &str, label: &str, kind: Kind, value: f64) -> Sensor {
    Sensor {
        id: format!("{chip}/{label}"),
        chip: chip.into(),
        label: label.into(),
        kind,
        value,
        high: None,
        critical: None,
    }
}

fn screen(panel: &mut SensorsPanel, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(110, height)).unwrap();
    terminal.draw(|f| panel.draw(f, f.area())).unwrap();
    terminal.backend().to_string()
}

fn with(sensors: Vec<Sensor>, scheduler: Option<&str>) -> SensorsPanel {
    let mut panel = SensorsPanel::reading(Arc::new(Nothing));
    panel.apply(Box::new(Message::Snapshot(Snapshot {
        sensors,
        scheduler: scheduler.map(str::to_owned),
        cards: vec![],
        fans: vec![],
        sleeping: vec![],
    })));
    panel
}

#[test]
fn the_footer_says_which_cards_are_asleep_and_not_read() {
    let mut panel = with(vec![sensor("a", "x", Kind::Fan, 1.0)], None);
    panel.apply(Box::new(Message::Snapshot(Snapshot {
        sleeping: vec!["AMD GPU 0000:03:00.0 (amdgpu)".into()],
        ..Snapshot::default()
    })));
    let text = screen(&mut panel, 8);
    assert!(text.lines().last().unwrap().contains("Asleep"), "{text}");
    assert!(text.contains("0000:03:00.0"));
}

#[test]
fn the_sensors_are_grouped_by_chip_with_their_values_and_units() {
    let mut panel = with(
        vec![
            sensor("k10temp", "Tctl", Kind::Temperature, 45.25),
            sensor("asus", "cpu_fan", Kind::Fan, 1200.0),
            sensor("asus", "vcore", Kind::Voltage, 1.212),
        ],
        None,
    );
    let text = screen(&mut panel, 14);
    for part in [
        "k10temp",
        "Tctl",
        "45.2 \u{b0}C",
        "asus",
        "1200 RPM",
        "1.212 V",
    ] {
        assert!(text.contains(part), "{part}: {text}");
    }
    assert_eq!(
        text.matches("asus").count(),
        1,
        "one heading for the chip: {text}"
    );
}

#[test]
fn the_one_under_the_cursor_has_its_detail_limits_and_summary() {
    let mut hot = sensor("k10temp", "Tctl", Kind::Temperature, 90.0);
    hot.high = Some(85.0);
    hot.critical = Some(105.0);
    let mut panel = with(vec![hot], None);
    for v in [60.0, 70.0] {
        panel.history.push(&Snapshot {
            sensors: vec![sensor("k10temp", "Tctl", Kind::Temperature, v)],
            scheduler: None,
            sleeping: vec![],
            cards: vec![],
            fans: vec![],
        });
    }
    let text = screen(&mut panel, 16);
    assert!(text.contains("k10temp \u{b7} Tctl"), "{text}");
    assert!(
        text.contains("85.0 \u{b0}C") && text.contains("105.0 \u{b0}C"),
        "{text}"
    );
    assert!(text.contains("low") && text.contains("average"), "{text}");
}

#[test]
fn past_the_limits_the_color_goes_yellow_and_then_red() {
    let mut s = sensor("c", "t", Kind::Temperature, 50.0);
    s.high = Some(60.0);
    s.critical = Some(80.0);
    assert_eq!(color(&s), palette::text());
    s.value = 65.0;
    assert_eq!(color(&s), palette::warn());
    s.value = 85.0;
    assert_eq!(color(&s), palette::bad());
}

#[test]
fn the_footer_names_the_scheduler_the_filter_and_a_pause() {
    let mut panel = with(vec![sensor("a", "x", Kind::Fan, 1.0)], Some("lavd_1.0"));
    let text = screen(&mut panel, 8);
    assert!(
        text.lines()
            .last()
            .unwrap()
            .contains("CPU scheduler: lavd_1.0"),
        "{text}"
    );
    panel.filter = Some(Kind::Fan);
    panel.paused = true;
    let last = screen(&mut panel, 8).lines().last().unwrap().to_owned();
    assert!(last.contains("Fans") && last.contains("Paused"), "{last}");
}

#[test]
fn before_the_first_reading_and_with_nothing_to_read_the_panel_says_so() {
    let mut waiting = SensorsPanel::reading(Arc::new(Nothing));
    assert!(screen(&mut waiting, 6).contains("Reading"));
    let mut empty = with(vec![], None);
    assert!(screen(&mut empty, 6).contains("No sensors"));
}

#[test]
fn a_graph_starts_at_zero_and_a_flat_line_stays_where_it_is() {
    let (data, max) = scaled(&[10.0, 20.0, 30.0, 40.0], 3, 40.0);
    assert_eq!((data.len(), max), (3, 1000));
    assert_eq!((data[0], data[2]), (500, 1000));
    let flat = scaled(&[35.0, 35.0, 35.0], 10, 100.0).0;
    assert!(flat.iter().all(|v| *v == 350), "{flat:?}");
    assert_eq!(
        scaled(&[200.0], 10, 100.0).0,
        [1000],
        "past the ceiling it is the ceiling"
    );
    assert!(scaled(&[], 10, 100.0).0.is_empty());
    assert_eq!(
        scaled(&[0.0], 10, 100.0).0,
        [BASELINE],
        "zero is still a line"
    );
}

#[test]
fn numbers_have_the_digits_that_mean_something_for_their_kind() {
    assert_eq!(number(Kind::Voltage, 1.2), "1.200");
    assert_eq!(number(Kind::Current, 2.5), "2.50");
    assert_eq!(number(Kind::Power, 65.04), "65.0");
    assert_eq!(number(Kind::Fan, 1200.4), "1200");
}

#[test]
fn many_sensors_scroll_to_keep_the_cursor_in_view() {
    let many: Vec<Sensor> = (0..40)
        .map(|n| sensor("c", &format!("s{n:02}"), Kind::Fan, 1.0))
        .collect();
    let mut panel = with(many, None);
    panel.handle_key(crossterm::event::KeyCode::End, sysdeck_panel::Focus::Work);
    assert!(screen(&mut panel, 10).contains("s39"));
}

#[test]
fn a_fan_that_can_be_controlled_says_whether_the_chip_or_a_hand_decides_and_how_to_change_it() {
    let fan = |enable, percent| sysdeck_core::fan::Fan {
        id: "x:y:1".into(),
        chip: "x".into(),
        hwmon: "hwmon3".into(),
        index: 1,
        rpm: Some(900),
        enable,
        percent,
    };
    let sensors = vec![sensor("x", "fan1", Kind::Fan, 900.0)];
    let mut sensors = sensors;
    sensors[0].id = "hwmon3/fan1".into();
    let mut panel = SensorsPanel::reading(Arc::new(Nothing));
    panel.apply(Box::new(Message::Snapshot(Snapshot {
        sensors: sensors.clone(),
        fans: vec![fan(Some(5), Some(50))],
        scheduler: None,
        sleeping: vec![],
        cards: vec![],
    })));
    let text = screen(&mut panel, 16);
    assert!(
        text.contains("The chip decides its speed") && text.contains("c: hold at a speed"),
        "{text}"
    );
    panel.apply(Box::new(Message::Snapshot(Snapshot {
        sensors,
        fans: vec![fan(Some(1), Some(60))],
        scheduler: None,
        sleeping: vec![],
        cards: vec![],
    })));
    assert!(screen(&mut panel, 16).contains("Held at 60 % by hand"));
}

#[test]
fn what_a_command_said_replaces_the_footer_and_is_cleaned() {
    let mut panel = with(vec![sensor("a", "x", Kind::Fan, 1.0)], Some("lavd"));
    panel.notice = Some(("boom\u{1b}[2J".into(), false));
    let last = screen(&mut panel, 8).lines().last().unwrap().to_owned();
    assert!(
        last.contains("boom?[2J") && !last.contains("lavd"),
        "{last}"
    );
}

#[test]
fn a_fan_that_follows_a_curve_says_which() {
    let fan = sysdeck_core::fan::Fan {
        id: "x:y:1".into(),
        chip: "x".into(),
        hwmon: "hwmon3".into(),
        index: 1,
        rpm: Some(900),
        enable: Some(1),
        percent: Some(45),
    };
    let mut sensors = vec![sensor("x", "fan1", Kind::Fan, 900.0)];
    sensors[0].id = "hwmon3/fan1".into();
    let mut panel = SensorsPanel::reading(Arc::new(Nothing));
    panel.apply(Box::new(Message::Snapshot(Snapshot {
        sensors,
        fans: vec![fan],
        scheduler: None,
        sleeping: vec![],
        cards: vec![],
    })));
    panel.apply(Box::new(Message::Following(vec![(
        "x:y:1".into(),
        "quiet".into(),
    )])));
    let text = screen(&mut panel, 16);
    assert!(
        text.contains("Follows the quiet curve") && text.contains("u: follow a curve"),
        "{text}"
    );
}
