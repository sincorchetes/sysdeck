//! The trend column.

use super::*;

#[test]
fn a_cgroup_with_history_shows_its_bars_in_the_accent_color() {
    let view = with_history(&[10.0, 90.0, 40.0]);

    let line = &body(&view, &[], NAME)[0];

    let bars: Vec<_> = trend(line)
        .into_iter()
        .filter(|s| !s.content.trim().is_empty())
        .collect();
    assert_eq!(bars.len(), 1);
    assert!(bars[0].content.contains('█'), "{:?}", bars[0].content);
    assert_eq!(
        bars[0].content.chars().count(),
        1,
        "three readings are less than one stretch of ten, so one bar"
    );
    assert_eq!(bars[0].style.fg, Some(palette::accent()));
}

#[test]
fn the_blanks_of_the_trend_have_no_color_so_a_selected_row_is_not_painted_in_blocks() {
    let view = with_history(&[90.0]);

    // The only row is the selected one, drawn reversed.
    let line = &body(&view, &[], NAME)[0];

    let blanks: Vec<_> = trend(line)
        .into_iter()
        .filter(|s| s.content.trim().is_empty())
        .collect();
    assert!(!blanks.is_empty());
    assert!(blanks.iter().all(|s| s.style.fg.is_none()), "{blanks:?}");
    assert!(line.style.add_modifier.contains(Modifier::REVERSED));
}

#[test]
fn a_cgroup_that_does_nothing_leaves_its_trend_empty() {
    let view = with_history(&[0.0, 0.0, 0.0]);

    let line = &body(&view, &[], NAME)[0];

    assert!(trend(line).iter().all(|s| s.content.trim().is_empty()));
    assert!(trend(line).iter().all(|s| s.style.fg.is_none()));
}

#[test]
fn a_cgroup_without_history_has_a_blank_trend() {
    let mut view = CgroupView::default();
    view.receive(Ok(reading(UnitUsage {
        cpu_percent: None,
        ..unit_with(GIB, Limits::default())
    })));

    let line = &body(&view, &[], NAME)[0];

    assert!(trend(line).iter().all(|s| s.content.trim().is_empty()));
}

#[test]
fn the_trend_takes_its_width_whatever_it_shows() {
    for cpus in [vec![0.0], vec![50.0], vec![50.0; 40]] {
        let line = &body(&with_history(&cpus), &[], NAME)[0];

        let width: usize = trend(line).iter().map(|s| s.content.chars().count()).sum();

        assert!(width >= TREND_WIDTH, "{cpus:?}: {width}");
    }
}
