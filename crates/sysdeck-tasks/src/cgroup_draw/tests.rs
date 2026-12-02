use ratatui::{style::Modifier, text::Line};
use sysdeck_core::{host::process::RawProcess, usage::UnitUsage};

use super::*;
use crate::{
    cgroup_job::CgroupReading,
    scope::{Scope, ScopeNote},
    sort::SortKey,
};

/// The tree as it is drawn on a wide terminal, with the name this wide.
fn body(view: &CgroupView, processes: &[ProcessUsage], width: usize) -> Vec<Line<'static>> {
    super::body(view, processes, Layout::Full, width)
}

fn head(view: &CgroupView, processes: &ProcessView, width: usize) -> Vec<Line<'static>> {
    super::head(view, processes, Layout::Full, width)
}

fn unit(name: &str, cgroup: &str, memory: u64) -> UnitUsage {
    UnitUsage {
        name: name.into(),
        cgroup: cgroup.into(),
        memory_bytes: Some(memory * 1024 * 1024),
        tasks: Some(3),
        cpu_percent: Some(12.5),
        ..UnitUsage::default()
    }
}

fn process(pid: u32, name: &str, cgroup: &str) -> ProcessUsage {
    ProcessUsage {
        io_rate: None,
        process: RawProcess {
            pid,
            parent: 1,
            name: name.into(),
            cgroup: cgroup.into(),
            resident_bytes: 5 * 1024 * 1024,
            threads: 4,
            ..RawProcess::default()
        },
        cpu_percent: Some(3.0),
    }
}

fn view_of(units: Vec<UnitUsage>, user_manager: bool) -> CgroupView {
    CgroupView {
        list: Load::Ready(CgroupReading {
            units,
            user_manager,
        }),
        sort: SortKey::Name,
        ..CgroupView::default()
    }
}

fn machine() -> CgroupView {
    view_of(
        vec![
            unit("system.slice", "/system.slice", 300),
            unit("sshd.service", "/system.slice/sshd.service", 20),
        ],
        true,
    )
}

/// The process view as it is once its list has come in.
fn listing(processes: Vec<ProcessUsage>) -> ProcessView {
    ProcessView {
        list: Load::Ready(processes),
        ..ProcessView::default()
    }
}

fn text(line: &Line<'_>) -> String {
    line.spans.iter().map(|s| s.content.as_ref()).collect()
}

#[test]
fn a_cgroup_is_indented_by_its_depth_and_marked_when_it_holds_others() {
    let lines = body(&machine(), &[], 30);

    assert!(
        text(&lines[0]).starts_with("▾ system.slice"),
        "{}",
        text(&lines[0])
    );
    assert!(
        text(&lines[1]).starts_with("    sshd.service"),
        "two for the level, two for no marker: {}",
        text(&lines[1])
    );
}

#[test]
fn a_folded_cgroup_has_its_own_marker_and_hides_what_is_inside() {
    let mut view = machine();
    view.folded.insert("/system.slice".into());

    let lines = body(&view, &[], 30);

    assert_eq!(lines.len(), 1);
    assert!(text(&lines[0]).starts_with("▸ system.slice"));
}

#[test]
fn each_row_shows_the_numbers_of_the_cgroup() {
    let lines = body(&machine(), &[], 30);

    let first = text(&lines[0]);
    assert!(first.contains("12.5%"), "{first}");
    assert!(first.contains("300.0 MiB"), "{first}");
    assert!(first.trim_end().ends_with('-'), "no I/O accounted: {first}");
}

#[test]
fn a_process_is_a_muted_row_with_its_pid_and_its_own_numbers() {
    let lines = body(
        &machine(),
        &[process(42, "sshd", "/system.slice/sshd.service")],
        30,
    );

    assert_eq!(lines.len(), 3);
    let row = text(&lines[2]);
    assert!(row.starts_with("      42 sshd"), "{row}");
    assert!(row.contains("3.0%") && row.contains("5.0 MiB"), "{row}");
    assert_eq!(lines[2].style.fg, Some(palette::muted()));
    assert_eq!(lines[1].style.fg, None, "a cgroup keeps the normal color");
}

#[test]
fn only_the_highlighted_row_is_reversed() {
    let mut view = machine();
    view.selected = 1;

    let lines = body(&view, &[], 30);

    let reversed: Vec<bool> = lines
        .iter()
        .map(|l| l.style.add_modifier.contains(Modifier::REVERSED))
        .collect();
    assert_eq!(reversed, [false, true]);
}

#[test]
fn the_head_has_the_sort_line_the_totals_and_the_column_names() {
    let processes = listing(vec![process(42, "sshd", "/system.slice/sshd.service")]);

    let lines = head(&machine(), &processes, 30);

    assert_eq!(lines.len(), 2);
    assert_eq!(
        text(&lines[0]),
        "Sorted by: name · 2 cgroups · 1 processes · your processes"
    );
    assert!(text(&lines[1]).starts_with("UNIT"), "{}", text(&lines[1]));
    assert!(text(&lines[1]).contains("MEMORY"));
}

#[test]
fn the_processes_are_not_counted_when_they_are_turned_off() {
    let mut view = machine();
    view.show_processes = false;
    let processes = ProcessView {
        note: Some(ScopeNote::Denied),
        ..listing(vec![process(42, "sshd", "/system.slice/sshd.service")])
    };

    let lines = head(&view, &processes, 30);

    assert_eq!(text(&lines[0]), "Sorted by: name · 2 cgroups");
    assert_eq!(lines.len(), 2, "no word about processes nobody asked for");
}

#[test]
fn what_stops_every_process_from_showing_is_said_in_the_head() {
    let processes = ProcessView {
        scope: Scope::Own,
        note: Some(ScopeNote::AuthenticationRequired),
        ..listing(vec![])
    };

    let lines = head(&machine(), &processes, 30);

    assert_eq!(lines.len(), 3);
    assert_eq!(lines[1].style.fg, Some(palette::warn()));
    assert!(text(&lines[1]).contains("Authentication is required"));
}

#[test]
fn a_session_that_could_not_be_read_is_said_in_the_head() {
    let view = view_of(vec![unit("a.slice", "/a.slice", 1)], false);

    let lines = head(&view, &ProcessView::default(), 30);

    assert_eq!(lines.len(), 3);
    assert_eq!(lines[1].style.fg, Some(palette::warn()));
    assert!(text(&lines[1]).contains("stops at your user manager"));
}

#[test]
fn before_anything_is_listed_the_head_names_no_columns() {
    for list in [Load::Idle, Load::Loading, Load::Failed("x".into())] {
        let view = CgroupView {
            list,
            ..CgroupView::default()
        };
        assert_eq!(head(&view, &ProcessView::default(), 30).len(), 1);
    }
    assert_eq!(
        head(&view_of(vec![], true), &ProcessView::default(), 30).len(),
        1
    );
}

#[test]
fn what_there_is_to_show_while_there_are_no_rows() {
    let with = |list| {
        let view = CgroupView {
            list,
            ..CgroupView::default()
        };
        text(&body(&view, &[], 30)[0])
    };
    assert_eq!(with(Load::Idle), "Loading cgroups…");
    assert_eq!(with(Load::Loading), "Loading cgroups…");
    assert_eq!(
        with(Load::Failed("no bus".into())),
        "Could not read the cgroups: no bus"
    );
    let empty = CgroupReading {
        units: vec![],
        user_manager: true,
    };
    assert_eq!(with(Load::Ready(empty)), "No cgroups.");
}
