//! The lines of the cgroup tree: the sort line, the column names and one row per cgroup
//! or process, indented by how deep it sits.

use ratatui::{
    style::{Modifier, Style},
    text::Line,
};
use rust_i18n::t;
use sysdeck_core::host::process::ProcessUsage;
use sysdeck_panel::{Load, palette};

use crate::{
    cells::{self, Cells},
    cgroups::{self, CgroupView, Item, Row},
    draw::sort_label,
    nice_text,
    proc_draw::{scope_label, scope_note_text},
    procs::ProcessView,
    signal_text::outcome_line,
    table, unit_text,
};

/// Spaces added to the name for each level the row sits down.
const INDENT: usize = 2;
const FOLDED: &str = "▸ ";
const UNFOLDED: &str = "▾ ";
const LEAF: &str = "  ";

/// The lines above the table: the sort line, what is said about the processes and the
/// user's systemd, and the column names once there is something to name them for.
pub fn head(view: &CgroupView, processes: &ProcessView, width: usize) -> Vec<Line<'static>> {
    let mut lines = vec![Line::styled(
        summary(view, processes),
        Style::new().fg(palette::MUTED),
    )];
    if view.show_processes
        && let Some(note) = &processes.note
    {
        lines.push(Line::styled(
            scope_note_text(note),
            Style::new().fg(palette::WARN),
        ));
    }
    if let Some(outcome) = &processes.outcome {
        lines.push(outcome_line(outcome));
    }
    if let Some(outcome) = &processes.nice_outcome {
        lines.push(nice_text::outcome_line(outcome));
    }
    if let Some(outcome) = &view.outcome {
        lines.push(unit_text::outcome_line(outcome));
    }
    if let Load::Ready(reading) = &view.list {
        if !reading.user_manager {
            lines.push(Line::styled(
                t!("cgroup_note.no_session").into_owned(),
                Style::new().fg(palette::WARN),
            ));
        }
        if !reading.units.is_empty() {
            lines.push(Line::styled(
                table::line(width, &header()),
                Style::new()
                    .fg(palette::ACCENT)
                    .add_modifier(Modifier::BOLD),
            ));
        }
    }
    lines
}

/// The sort line: what it is sorted by, how many cgroups and, when they are shown, how
/// many processes and whose.
fn summary(view: &CgroupView, processes: &ProcessView) -> String {
    let mut text = t!("sorted_by", key = sort_label(view.sort)).into_owned();
    if let Load::Ready(reading) = &view.list {
        let total = reading.units.len();
        text.push_str(&format!(" · {}", t!("cgroup_summary", total = total)));
        if view.show_processes {
            let placed = cgroups::placeable(cgroups::listed(&processes.list));
            text.push_str(&format!(
                " · {} · {}",
                t!("cgroup_processes", total = placed),
                scope_label(processes.scope)
            ));
        }
    }
    text
}

pub fn body(view: &CgroupView, processes: &[ProcessUsage], width: usize) -> Vec<Line<'static>> {
    match &view.list {
        Load::Idle | Load::Loading => vec![Line::from(t!("cgroup_loading").into_owned())],
        Load::Failed(reason) => {
            vec![Line::from(t!("cgroup_error", reason = reason).into_owned())]
        }
        Load::Ready(reading) if reading.units.is_empty() => {
            vec![Line::from(t!("cgroup_empty").into_owned())]
        }
        Load::Ready(_) => {
            let rows = view.rows(processes);
            let selected = view.selected_index(rows.len());
            let highlight = Style::new().add_modifier(Modifier::REVERSED);
            rows.iter()
                .enumerate()
                .map(|(at, row)| {
                    let line = row_line(view, row, width);
                    if at == selected {
                        line.patch_style(highlight)
                    } else {
                        line
                    }
                })
                .collect()
        }
    }
}

/// The column names: the same as the services', but the first one is not a service.
fn header() -> Cells {
    let mut names = cells::header();
    names[0] = t!("col.cgroup").into_owned();
    names
}

/// One row as a line: a cgroup in the normal color, a process muted.
fn row_line(view: &CgroupView, row: &Row, width: usize) -> Line<'static> {
    let indent = " ".repeat(row.depth * INDENT);
    match row.item {
        Item::Unit(unit) => {
            let marker = match (row.has_children, view.is_folded(unit)) {
                (false, _) => LEAF,
                (true, true) => FOLDED,
                (true, false) => UNFOLDED,
            };
            let mut cells = cells::row(unit);
            cells[0] = format!("{indent}{marker}{}", unit.name);
            Line::from(table::line(width, &cells))
        }
        Item::Process(usage) => {
            let process = &usage.process;
            let cells = [
                format!("{indent}{LEAF}{} {}", process.pid, process.name),
                cells::percent(usage.cpu_percent),
                cells::bytes(Some(process.resident_bytes)),
                cells::count(Some(u64::from(process.threads))),
                cells::bytes(None),
                cells::bytes(None),
            ];
            Line::styled(table::line(width, &cells), Style::new().fg(palette::MUTED))
        }
    }
}

#[cfg(test)]
mod tests;
