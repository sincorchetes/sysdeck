use sysdeck_core::host::process::RawProcess;

use super::*;

fn usage(pid: u32, parent: u32, cpu: Option<f64>) -> ProcessUsage {
    ProcessUsage {
        io_rate: None,
        process: RawProcess {
            pid,
            parent,
            name: "sshd".into(),
            command: "sshd -D".into(),
            state: 'S',
            threads: 3,
            user: "root".into(),
            resident_bytes: 5 * 1024 * 1024,
            unit: Some("sshd.service".into()),
            ..RawProcess::default()
        },
        cpu_percent: cpu,
    }
}

fn view(list: Load<Vec<ProcessUsage>>) -> ProcessView {
    ProcessView {
        list,
        ..ProcessView::default()
    }
}

fn text(line: &Line) -> String {
    line.spans.iter().map(|s| s.content.as_ref()).collect()
}

#[test]
fn a_row_shows_every_column_and_the_command() {
    let lines = body(&view(Load::Ready(vec![usage(42, 1, Some(12.34))])), 100);
    assert_eq!(lines.len(), 1);
    let row = text(&lines[0]);
    for want in [
        "     42",
        "root",
        "12.3",
        "5.0 MiB",
        "sshd.service",
        "sshd -D",
    ] {
        assert!(row.contains(want), "{want:?} not in {row:?}");
    }
}

#[test]
fn a_missing_percentage_and_unit_show_a_dash() {
    let mut process = usage(1, 0, None);
    process.process.unit = None;
    process.process.command = "sshd".into();
    let row = text(&body(&view(Load::Ready(vec![process])), 100)[0]);
    assert_eq!(row.matches(" -").count(), 2, "{row:?}");
}

#[test]
fn the_selected_row_is_the_only_one_reversed() {
    let list = vec![usage(1, 0, Some(5.0)), usage(2, 0, Some(1.0))];
    let mut view = view(Load::Ready(list));
    let reversed = |line: &Line| line.style.add_modifier.contains(Modifier::REVERSED);
    let lines = body(&view, 100);
    assert!(reversed(&lines[0]) && !reversed(&lines[1]));
    view.selected = 1;
    let lines = body(&view, 100);
    assert!(!reversed(&lines[0]) && reversed(&lines[1]));
    view.selected = 9;
    let lines = body(&view, 100);
    assert!(!reversed(&lines[0]) && reversed(&lines[1]), "past the end");
}

#[test]
fn the_cpu_cell_is_colored_by_load() {
    for (cpu, color) in [
        (None, palette::muted()),
        (Some(5.0), palette::good()),
        (Some(30.0), palette::warn()),
        (Some(69.9), palette::warn()),
        (Some(70.0), palette::bad()),
        (Some(250.0), palette::bad()),
    ] {
        let line = &body(&view(Load::Ready(vec![usage(1, 0, cpu)])), 100)[0];
        assert_eq!(line.spans[CPU_COLUMN].style.fg, Some(color), "{cpu:?}");
    }
}

#[test]
fn the_state_cell_of_a_row_has_the_color_of_its_state_and_the_others_have_none() {
    let mut process = usage(1, 0, None);
    process.process.state = 'R';
    let line = &body(&view(Load::Ready(vec![process])), 100)[0];
    assert_eq!(line.spans[STATE_COLUMN].style.fg, Some(palette::good()));
    for column in [0, 1, 3, 5, 6, 7] {
        assert_eq!(line.spans[column].style.fg, None, "column {column}");
    }
}

#[test]
fn the_state_is_colored() {
    for (state, color) in [
        ('R', palette::good()),
        ('D', palette::warn()),
        ('Z', palette::bad()),
        ('T', palette::bad()),
        ('S', palette::muted()),
    ] {
        assert_eq!(state_color(state), color);
    }
}

#[test]
fn in_a_tree_children_are_indented_under_their_parent() {
    let mut tree = view(Load::Ready(vec![usage(1, 0, None), usage(2, 1, None)]));
    tree.tree = true;
    tree.sort = ProcSort::Pid;
    let lines = body(&tree, 100);
    assert!(text(&lines[0]).ends_with(" sshd -D"));
    assert!(
        text(&lines[1]).ends_with("   sshd -D"),
        "{:?}",
        text(&lines[1])
    );
}

#[test]
fn a_long_command_is_cut_to_the_width() {
    let mut process = usage(1, 0, None);
    process.process.command = "x".repeat(300);
    let line = &body(&view(Load::Ready(vec![process])), 80)[0];
    assert_eq!(text(line).chars().count(), 80);
    assert!(text(line).ends_with('…'));
}

#[test]
fn the_head_has_the_sort_the_summary_and_the_column_names() {
    let mut v = view(Load::Ready(vec![usage(1, 0, None), usage(2, 1, None)]));
    v.tree = true;
    let lines = head(&v, 100);
    assert_eq!(lines.len(), 2);
    let note = text(&lines[0]);
    assert!(note.contains("Sorted by: CPU"), "{note}");
    assert!(note.contains("Tree"), "{note}");
    assert!(note.contains("2 tasks, 6 threads, 0 running"), "{note}");
    let names = text(&lines[1]);
    assert!(names.starts_with("    PID USER"), "{names:?}");
    assert!(names.contains("COMMAND"), "{names:?}");
}

#[test]
fn before_the_data_the_head_has_no_column_names() {
    assert_eq!(head(&view(Load::Loading), 100).len(), 1);
    assert_eq!(head(&view(Load::Ready(vec![])), 100).len(), 1);
}

#[test]
fn loading_empty_and_failed_have_their_message() {
    for (list, want) in [
        (Load::Idle, "Loading processes"),
        (Load::Loading, "Loading processes"),
        (Load::Ready(vec![]), "No processes"),
        (Load::Failed("boom".into()), "boom"),
    ] {
        let lines = body(&view(list), 100);
        assert!(text(&lines[0]).contains(want), "{want}");
    }
}

#[test]
fn the_filter_hides_the_other_processes_and_says_so_when_none_is_left() {
    let mut v = view(Load::Ready(vec![usage(1, 0, None), usage(22, 0, None)]));
    v.filter = "22".into();
    assert_eq!(body(&v, 100).len(), 1);
    v.filter = "zzz".into();
    let lines = body(&v, 100);
    assert_eq!(lines.len(), 1);
    assert!(text(&lines[0]).contains("No process matches"));
}

#[test]
fn the_head_shows_the_filter_with_a_cursor_only_while_typing() {
    let mut v = view(Load::Ready(vec![usage(1, 0, None)]));
    assert!(!text(&head(&v, 100)[0]).contains("Filter"));
    v.filter = "ssh".into();
    let kept = text(&head(&v, 100)[0]);
    assert!(
        kept.contains("Filter: ssh") && !kept.contains('▏'),
        "{kept}"
    );
    v.editing = true;
    assert!(text(&head(&v, 100)[0]).contains("Filter: ssh▏"));
    v.filter.clear();
    assert!(text(&head(&v, 100)[0]).contains("Filter: ▏"));
}

#[test]
fn the_head_names_the_scope() {
    let mut v = view(Load::Ready(vec![usage(1, 0, Some(1.0))]));
    assert!(text(&head(&v, 100)[0]).contains("your processes"));
    v.scope = Scope::All;
    let first = text(&head(&v, 100)[0]);
    assert!(
        first.contains("all processes") && !first.contains("your processes"),
        "{first}"
    );
}

#[test]
fn a_scope_note_takes_its_own_line_between_the_sort_line_and_the_columns() {
    let mut v = view(Load::Ready(vec![usage(1, 0, Some(1.0))]));
    assert_eq!(head(&v, 100).len(), 2);
    for (note, want) in [
        (
            ScopeNote::AuthenticationRequired,
            "Authentication is required",
        ),
        (ScopeNote::Denied, "Not authorized"),
        (ScopeNote::Unavailable, "sysdeckd service is not running"),
        (
            ScopeNote::Failed("boom".into()),
            "Could not list every process: boom",
        ),
    ] {
        v.note = Some(note);
        let lines = head(&v, 100);
        assert_eq!(lines.len(), 3);
        assert!(
            text(&lines[1]).contains(want),
            "{want}: {:?}",
            text(&lines[1])
        );
        assert!(text(&lines[2]).contains("PID"), "the columns come last");
    }
}

fn with_io(read: f64, write: f64) -> ProcessUsage {
    ProcessUsage {
        io_rate: Some(sysdeck_core::host::process::IoRate { read, write }),
        ..usage(1, 0, Some(1.0))
    }
}

#[test]
fn a_wide_terminal_shows_how_fast_a_process_reads_and_writes_the_disk() {
    let v = view(Load::Ready(vec![with_io(1536.0, 5.0 * 1024.0 * 1024.0)]));

    let row = text(&body(&v, 140)[0]);
    let header = text(&head(&v, 140)[1]);

    assert!(
        row.contains("1.5 KiB/s") && row.contains("5.0 MiB/s"),
        "{row:?}"
    );
    assert!(
        header.contains("IO R/s") && header.contains("IO W/s"),
        "{header:?}"
    );
}

#[test]
fn a_process_whose_io_is_unknown_shows_dashes_in_the_disk_columns() {
    let v = view(Load::Ready(vec![usage(1, 0, Some(1.0))]));

    let row = text(&body(&v, 140)[0]);

    assert!(row.contains("-          -"), "{row:?}");
}

#[test]
fn a_narrow_terminal_leaves_the_disk_columns_out_and_the_command_keeps_its_room() {
    let v = view(Load::Ready(vec![with_io(1536.0, 0.0)]));

    let row = text(&body(&v, 100)[0]);
    let header = text(&head(&v, 100)[1]);

    assert!(!row.contains("KiB/s"), "{row:?}");
    assert!(!header.contains("IO R/s"), "{header:?}");
    assert!(row.contains("sshd"), "{row:?}");
}
