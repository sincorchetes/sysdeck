use sysdeck_core::host::pressure::Averages;

use super::*;

fn stall(some: f64, full: Option<f64>) -> Stall {
    let averages = |ten| Averages {
        ten_seconds: ten,
        minute: 0.0,
        five_minutes: 0.0,
    };
    Stall {
        some: averages(some),
        full: full.map(averages),
    }
}

fn text(line: &Line<'_>) -> String {
    line.spans.iter().map(|s| s.content.as_ref()).collect()
}

#[test]
fn a_kernel_without_pressure_has_no_line() {
    assert_eq!(line(&Pressure::default()), None);
}

#[test]
fn each_resource_shows_the_time_some_task_was_stalled_and_the_time_all_were() {
    let pressure = Pressure {
        cpu: Some(stall(2.38, None)),
        memory: Some(stall(0.0, Some(0.0))),
        io: Some(stall(90.23, Some(84.1))),
    };

    let line = line(&pressure).unwrap();

    assert_eq!(
        text(&line),
        "Pressure (10 s)  cpu 2.4%  mem 0.0% (0.0%)  io 90.2% (84.1%)   stalled: some (all)"
    );
}

#[test]
fn a_resource_the_kernel_does_not_keep_is_left_out() {
    let pressure = Pressure {
        io: Some(stall(1.0, None)),
        ..Pressure::default()
    };

    let text = text(&line(&pressure).unwrap());

    assert!(text.contains("io 1.0%"), "{text}");
    assert!(!text.contains("cpu") && !text.contains("mem"), "{text}");
}

#[test]
fn the_color_changes_at_a_tenth_and_at_two_fifths_of_the_time() {
    assert_eq!(color(0.0), palette::good());
    assert_eq!(color(9.9), palette::good());
    assert_eq!(color(10.0), palette::warn());
    assert_eq!(color(39.9), palette::warn());
    assert_eq!(color(40.0), palette::bad());
    assert_eq!(color(100.0), palette::bad());
}

#[test]
fn each_resource_has_the_color_of_its_own_pressure() {
    let pressure = Pressure {
        cpu: Some(stall(1.0, None)),
        memory: Some(stall(20.0, None)),
        io: Some(stall(90.0, None)),
    };

    let line = line(&pressure).unwrap();

    let colors: Vec<Option<Color>> = line
        .spans
        .iter()
        .filter(|s| s.content.contains('%'))
        .map(|s| s.style.fg)
        .collect();
    assert_eq!(
        colors,
        [
            Some(palette::good()),
            Some(palette::warn()),
            Some(palette::bad())
        ]
    );
}

#[test]
fn the_words_come_in_spanish_too() {
    assert_eq!(t!("pressure.title", locale = "es-ES"), "Presión (10 s)");
}
