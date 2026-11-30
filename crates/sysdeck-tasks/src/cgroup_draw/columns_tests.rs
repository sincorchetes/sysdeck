//! The trend and the limit of the tree, and the colors that tell memory near its limit.

use sysdeck_core::{host::process::RawProcess, limit::Limits};

use super::*;
use crate::{cgroup_job::CgroupReading, sort::SortKey};

const GIB: u64 = 1 << 30;

fn unit_with(memory: u64, limits: Limits) -> UnitUsage {
    UnitUsage {
        name: "nginx.service".into(),
        cgroup: "/system.slice/nginx.service".into(),
        memory_bytes: Some(memory),
        cpu_percent: Some(50.0),
        limits,
        ..UnitUsage::default()
    }
}

fn reading(unit: UnitUsage) -> CgroupReading {
    CgroupReading {
        units: vec![unit],
        user_manager: true,
    }
}

fn view_of(unit: UnitUsage) -> CgroupView {
    let mut view = CgroupView {
        sort: SortKey::Name,
        ..CgroupView::default()
    };
    view.receive(Ok(reading(unit)));
    view
}

fn limited(memory: u64, max: Option<u64>, high: Option<u64>) -> CgroupView {
    let limits = Limits {
        memory_max: max,
        memory_high: high,
        ..Limits::default()
    };
    view_of(unit_with(memory, limits))
}

fn text(line: &Line<'_>) -> String {
    line.spans.iter().map(|s| s.content.as_ref()).collect()
}

#[test]
fn the_columns_are_the_services_with_a_trend_and_a_limit_among_them() {
    let lines = head(&limited(0, None, None), &ProcessView::default(), 20);

    let names: Vec<String> = text(&lines[1])
        .split("  ")
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect();
    assert_eq!(
        names,
        [
            "UNIT",
            "CPU",
            "CPU 8 MIN",
            "MEMORY",
            "LIMIT",
            "TASKS",
            "IO READ",
            "IO WRITE"
        ]
    );
}

#[test]
fn the_name_takes_what_the_eight_columns_leave() {
    // 7 + 16 + 10 + 10 + 6 + 10 + 10 plus seven gaps of 2.
    assert_eq!(name_width(200), 200 - 83);
    assert_eq!(name_width(20), 12);
}

#[test]
fn a_cgroup_with_history_shows_its_trend_in_its_own_color() {
    let mut view = view_of(unit_with(GIB, Limits::default()));
    for cpu in [10.0, 90.0, 40.0] {
        let busy = UnitUsage {
            cpu_percent: Some(cpu),
            ..unit_with(GIB, Limits::default())
        };
        view.receive(Ok(reading(busy)));
    }

    let line = &body(&view, &[], 30)[0];

    let trend = &line.spans[TREND];
    assert!(trend.content.contains('█'), "{:?}", trend.content);
    assert_eq!(
        trend.content.trim().chars().count(),
        1,
        "four readings are less than one stretch of ten, so one bar"
    );
    assert_eq!(trend.style.fg, Some(palette::ACCENT));
}

#[test]
fn a_cgroup_without_history_has_a_blank_trend() {
    let mut view = CgroupView::default();
    view.receive(Ok(reading(UnitUsage {
        cpu_percent: None,
        ..unit_with(GIB, Limits::default())
    })));

    let line = &body(&view, &[], 30)[0];

    assert_eq!(line.spans[TREND].content.trim(), "");
}

#[test]
fn the_limit_is_shown_next_to_the_memory() {
    let line = &body(&limited(GIB, Some(2 * GIB), None), &[], 30)[0];

    assert_eq!(line.spans[MEMORY].content.trim(), "1.0 GiB");
    assert_eq!(line.spans[LIMIT].content.trim(), "2.0 GiB");
}

#[test]
fn a_unit_with_no_limit_shows_a_dash_and_no_color() {
    let line = &body(&limited(GIB, None, None), &[], 30)[0];

    assert_eq!(line.spans[LIMIT].content.trim(), "-");
    assert_eq!(line.spans[MEMORY].style.fg, None);
    assert_eq!(line.spans[LIMIT].style.fg, None);
}

#[test]
fn the_soft_limit_is_shown_when_there_is_no_hard_one_and_the_hard_one_wins() {
    let soft = &body(&limited(GIB, None, Some(4 * GIB)), &[], 30)[0];
    let both = &body(&limited(GIB, Some(8 * GIB), Some(4 * GIB)), &[], 30)[0];

    assert_eq!(soft.spans[LIMIT].content.trim(), "4.0 GiB");
    assert_eq!(both.spans[LIMIT].content.trim(), "8.0 GiB");
}

#[test]
fn memory_far_from_its_limit_has_no_color() {
    let line = &body(&limited(GIB, Some(10 * GIB), None), &[], 30)[0];

    assert_eq!(line.spans[MEMORY].style.fg, None);
    assert_eq!(line.spans[LIMIT].style.fg, None);
}

#[test]
fn memory_near_its_limit_turns_yellow_and_at_it_red_in_both_columns() {
    let near = &body(&limited(85 * GIB / 100, Some(GIB), None), &[], 30)[0];
    let at = &body(&limited(99 * GIB / 100, Some(GIB), None), &[], 30)[0];

    for (line, color) in [(near, palette::WARN), (at, palette::BAD)] {
        assert_eq!(line.spans[MEMORY].style.fg, Some(color));
        assert_eq!(line.spans[LIMIT].style.fg, Some(color));
        assert_eq!(line.spans[0].style.fg, None, "the name keeps its color");
    }
}

#[test]
fn the_color_changes_at_four_fifths_and_at_nineteen_twentieths() {
    let ratio = |used: u64| proximity(Some(used), Some(100));

    assert_eq!(ratio(79), None);
    assert_eq!(ratio(80), Some(palette::WARN));
    assert_eq!(ratio(94), Some(palette::WARN));
    assert_eq!(ratio(95), Some(palette::BAD));
    assert_eq!(ratio(500), Some(palette::BAD), "past the limit");
}

#[test]
fn there_is_no_color_without_a_memory_figure_or_a_limit() {
    assert_eq!(proximity(None, Some(100)), None);
    assert_eq!(proximity(Some(100), None), None);
    assert_eq!(
        proximity(Some(1), Some(0)),
        Some(palette::BAD),
        "a limit of zero is nothing to divide by"
    );
}

#[test]
fn a_process_has_no_trend_and_no_limit_and_stays_muted() {
    let mut view = limited(GIB, None, None);
    view.sort = SortKey::Name;
    let process = ProcessUsage {
        process: RawProcess {
            pid: 9,
            parent: 1,
            name: "nginx".into(),
            cgroup: "/system.slice/nginx.service".into(),
            resident_bytes: 5 * 1024 * 1024,
            threads: 4,
            ..RawProcess::default()
        },
        cpu_percent: Some(3.0),
    };

    let lines = body(&view, &[process], 30);

    assert_eq!(lines.len(), 2);
    assert_eq!(lines[1].style.fg, Some(palette::MUTED));
    let row = text(&lines[1]);
    assert!(row.contains("9 nginx") && row.contains("5.0 MiB"), "{row}");
    assert_eq!(
        row.matches('-').count(),
        3,
        "no limit, no read, no write: {row}"
    );
}

#[test]
fn every_row_is_as_long_as_the_others() {
    let view = limited(GIB, Some(2 * GIB), None);
    let lines = body(&view, &[], 30);

    let header = head(&view, &ProcessView::default(), 30);

    assert_eq!(
        text(&lines[0]).chars().count(),
        text(&header[1]).chars().count()
    );
}
