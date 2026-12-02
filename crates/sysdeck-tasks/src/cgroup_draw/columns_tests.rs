//! The trend and the limit of the tree, and the colors that tell memory near its limit.

use sysdeck_core::{host::process::RawProcess, limit::Limits};

use super::*;
use crate::{cgroup_job::CgroupReading, sort::SortKey};

const GIB: u64 = 1 << 30;
/// The width the names are given in these tests.
const NAME: usize = 30;

/// The tree as it is drawn on a wide terminal, with the name this wide.
fn body(view: &CgroupView, processes: &[ProcessUsage], width: usize) -> Vec<Line<'static>> {
    super::body(view, processes, Layout::Full, width)
}

fn head(view: &CgroupView, processes: &ProcessView, width: usize) -> Vec<Line<'static>> {
    super::head(view, processes, Layout::Full, width)
}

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

/// A view that has read the CPU of its unit at each of `cpus`.
fn with_history(cpus: &[f64]) -> CgroupView {
    let mut view = CgroupView::default();
    for cpu in cpus {
        let unit = UnitUsage {
            cpu_percent: Some(*cpu),
            ..unit_with(GIB, Limits::default())
        };
        view.receive(Ok(reading(unit)));
    }
    view
}

fn text(line: &Line<'_>) -> String {
    line.spans.iter().map(|s| s.content.as_ref()).collect()
}

/// Where the cell at index `at` of a row ends, counting characters from the left.
fn column_end(at: usize) -> usize {
    NAME + Layout::Full.widths()[..at]
        .iter()
        .map(|width| 2 + width)
        .sum::<usize>()
}

/// The spans of the line that lie between two offsets.
fn between<'a>(line: &'a Line<'static>, from: usize, to: usize) -> Vec<&'a Span<'static>> {
    let mut start = 0;
    let mut found = vec![];
    for span in &line.spans {
        let end = start + span.content.chars().count();
        if start < to && end > from {
            found.push(span);
        }
        start = end;
    }
    found
}

/// The span that holds the last character of the cell at index `at`: its number.
fn cell<'a>(line: &'a Line<'static>, at: usize) -> &'a Span<'static> {
    let last = column_end(at) - 1;
    between(line, last, last + 1)[0]
}

/// The spans of the trend, whatever number of them it takes.
fn trend<'a>(line: &'a Line<'static>) -> Vec<&'a Span<'static>> {
    between(line, column_end(TREND) - TREND_WIDTH, column_end(TREND))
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
            "IO READ/s",
            "IO WRITE/s",
            "NET ↓",
            "NET ↑"
        ]
    );
}

#[test]
fn the_name_takes_what_the_columns_leave_in_the_layout_the_width_gets() {
    assert_eq!(name_width(200), (Layout::Full, 200 - 111));
    assert_eq!(name_width(120), (Layout::NoNet, 120 - 85));
    assert_eq!(name_width(80), (Layout::Compact, 80 - 67));
    assert_eq!(
        name_width(50),
        (Layout::Compact, 12),
        "never less than the minimum"
    );
}

#[test]
fn the_limit_is_shown_next_to_the_memory() {
    let line = &body(&limited(GIB, Some(2 * GIB), None), &[], NAME)[0];

    assert_eq!(cell(line, MEMORY).content.trim(), "1.0 GiB");
    assert_eq!(cell(line, LIMIT).content.trim(), "2.0 GiB");
}

#[test]
fn a_unit_with_no_limit_shows_a_dash_and_no_color() {
    let line = &body(&limited(GIB, None, None), &[], NAME)[0];

    assert_eq!(cell(line, LIMIT).content.trim(), "-");
    assert_eq!(cell(line, MEMORY).style.fg, None);
    assert_eq!(cell(line, LIMIT).style.fg, None);
}

#[test]
fn the_soft_limit_is_shown_when_there_is_no_hard_one_and_the_hard_one_wins() {
    let soft = &body(&limited(GIB, None, Some(4 * GIB)), &[], NAME)[0];
    let both = &body(&limited(GIB, Some(8 * GIB), Some(4 * GIB)), &[], NAME)[0];

    assert_eq!(cell(soft, LIMIT).content.trim(), "4.0 GiB");
    assert_eq!(cell(both, LIMIT).content.trim(), "8.0 GiB");
}

#[test]
fn memory_far_from_its_limit_has_no_color() {
    let line = &body(&limited(GIB, Some(10 * GIB), None), &[], NAME)[0];

    assert_eq!(cell(line, MEMORY).style.fg, None);
    assert_eq!(cell(line, LIMIT).style.fg, None);
}

#[test]
fn memory_near_its_limit_turns_yellow_and_at_it_red_in_both_columns() {
    let near = &body(&limited(85 * GIB / 100, Some(GIB), None), &[], NAME)[0];
    let at = &body(&limited(99 * GIB / 100, Some(GIB), None), &[], NAME)[0];

    for (line, color) in [(near, palette::warn()), (at, palette::bad())] {
        assert_eq!(cell(line, MEMORY).style.fg, Some(color));
        assert_eq!(cell(line, LIMIT).style.fg, Some(color));
        assert_eq!(line.spans[0].style.fg, None, "the name keeps its color");
    }
}

#[test]
fn the_color_changes_at_four_fifths_and_at_nineteen_twentieths() {
    let ratio = |used: u64| proximity(Some(used), Some(100));

    assert_eq!(ratio(79), None);
    assert_eq!(ratio(80), Some(palette::warn()));
    assert_eq!(ratio(94), Some(palette::warn()));
    assert_eq!(ratio(95), Some(palette::bad()));
    assert_eq!(ratio(500), Some(palette::bad()), "past the limit");
}

#[test]
fn there_is_no_color_without_a_memory_figure_or_a_limit() {
    assert_eq!(proximity(None, Some(100)), None);
    assert_eq!(proximity(Some(100), None), None);
    assert_eq!(
        proximity(Some(1), Some(0)),
        Some(palette::bad()),
        "a limit of zero is nothing to divide by"
    );
}

#[test]
fn a_process_has_no_trend_and_no_limit_and_stays_muted() {
    let mut view = limited(GIB, None, None);
    view.sort = SortKey::Name;
    let process = ProcessUsage {
        io_rate: None,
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

    let lines = body(&view, &[process], NAME);

    assert_eq!(lines.len(), 2);
    assert_eq!(lines[1].style.fg, Some(palette::muted()));
    let row = text(&lines[1]);
    assert!(row.contains("9 nginx") && row.contains("5.0 MiB"), "{row}");
    assert_eq!(
        row.matches('-').count(),
        5,
        "no limit, and neither disk nor network: {row}"
    );
}

#[test]
fn every_row_is_as_long_as_the_others() {
    let view = limited(GIB, Some(2 * GIB), None);
    let lines = body(&view, &[], NAME);

    let header = head(&view, &ProcessView::default(), NAME);

    assert_eq!(
        text(&lines[0]).chars().count(),
        text(&header[1]).chars().count()
    );
}

#[test]
fn the_name_of_a_unit_is_shown_without_systemds_escapes() {
    let mut view = CgroupView::default();
    view.receive(Ok(reading(UnitUsage {
        name: "app-gnome\\x2dsession\\x2dmanager.slice".into(),
        cgroup: "/user.slice/app-gnome\\x2dsession\\x2dmanager.slice".into(),
        ..UnitUsage::default()
    })));

    let line = &body(&view, &[], 40)[0];

    assert!(text(line).contains("app-gnome-session-manager.slice"));
    assert!(!text(line).contains("\\x2d"));
}

mod trend;
