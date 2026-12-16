use super::*;
use crate::model::{Kind, Sensor};

fn snapshot(values: &[(&str, f64)]) -> Snapshot {
    Snapshot {
        sensors: values
            .iter()
            .map(|(id, value)| Sensor {
                id: (*id).into(),
                chip: "c".into(),
                label: "l".into(),
                kind: Kind::Temperature,
                value: *value,
                high: None,
                critical: None,
            })
            .collect(),
        scheduler: None,
        sleeping: vec![],
        cards: vec![],
        fans: vec![],
    }
}

#[test]
fn readings_pile_up_and_the_summary_tells_low_high_and_average() {
    let mut history = History::default();
    for v in [10.0, 30.0, 20.0] {
        history.push(&snapshot(&[("a", v)]));
    }
    assert_eq!(history.series("a"), [10.0, 30.0, 20.0]);
    assert_eq!(history.summary("a"), Some((10.0, 30.0, 20.0)));
    assert_eq!(history.summary("nothing"), None);
}

#[test]
fn only_the_last_readings_are_kept_and_a_sensor_that_is_gone_is_forgotten() {
    let mut history = History::default();
    for n in 0..KEPT + 50 {
        history.push(&snapshot(&[("a", n as f64), ("b", 1.0)]));
    }
    assert_eq!(history.series("a").len(), KEPT);
    assert_eq!(history.series("a")[0], 50.0);
    history.push(&snapshot(&[("a", 0.0)]));
    assert!(history.series("b").is_empty());
}
