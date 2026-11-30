//! The lines of the cgroup tree: the sort line, the column names and one row per cgroup
//! or process, indented by how deep it sits.
//!
//! Next to the CPU of a cgroup goes its trend over the last minutes, and next to its
//! memory the limit it has, colored when the memory gets close to it.

use ratatui::{
    style::{Color, Modifier, Style},
    text::{Line, Span},
};
use rust_i18n::t;
use sysdeck_core::{host::process::ProcessUsage, usage::UnitUsage};
use sysdeck_panel::{Load, palette};

use crate::{
    cells,
    cgroups::{self, CgroupView, Item, Row},
    draw::sort_label,
    nice_text,
    proc_draw::{scope_label, scope_note_text},
    procs::ProcessView,
    signal_text::outcome_line,
    sparkline, table, unit_name, unit_text,
};

/// Spaces added to the name for each level the row sits down.
const INDENT: usize = 2;
const FOLDED: &str = "▸ ";
const UNFOLDED: &str = "▾ ";
const LEAF: &str = "  ";

/// Bars in the trend, and readings to each: at one every three seconds, sixteen bars of
/// ten readings show the last eight minutes.
const TREND_WIDTH: usize = 16;
const TREND_BUCKET: usize = 10;

/// Widths of the columns after the name: CPU, trend, memory, limit, tasks, I/O read, I/O
/// write.
const WIDTHS: [usize; 7] = [7, TREND_WIDTH, 10, 10, 6, 10, 10];
const TREND: usize = 2;
const MEMORY: usize = 3;
const LIMIT: usize = 4;

/// From this much of its limit a unit's memory is worth a look, and from this it is about
/// to hit it.
const CLOSE: f64 = 0.8;
const AT_THE_LIMIT: f64 = 0.95;

/// Width left for the name in a tree `total` columns wide.
pub fn name_width(total: u16) -> usize {
    table::name_width_for(total, &WIDTHS)
}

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
                table::columns(width, &header(), &WIDTHS).concat(),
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

/// The column names: the services', with a trend and a limit among them, and the first
/// one not a service.
fn header() -> Vec<String> {
    let names = cells::header();
    [
        t!("col.cgroup").into_owned(),
        names[1].clone(),
        t!("col.trend").into_owned(),
        names[2].clone(),
        t!("col.limit").into_owned(),
        names[3].clone(),
        names[4].clone(),
        names[5].clone(),
    ]
    .to_vec()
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
            let name = format!("{indent}{marker}{}", unit_name::pretty(&unit.name));
            let cells = unit_cells(view, unit, name);
            let close = proximity(unit.memory_bytes, memory_limit(unit));
            let columns = table::columns(width, &cells, &WIDTHS);
            Line::from(
                columns
                    .into_iter()
                    .enumerate()
                    .flat_map(|(at, text)| spans_of(at, text, close))
                    .collect::<Vec<_>>(),
            )
        }
        Item::Process(usage) => {
            let process = &usage.process;
            let name = format!("{indent}{LEAF}{} {}", process.pid, process.name);
            let cells = [
                name,
                cells::percent(usage.cpu_percent),
                String::new(),
                cells::bytes(Some(process.resident_bytes)),
                cells::bytes(None),
                cells::count(Some(u64::from(process.threads))),
                cells::bytes(None),
                cells::bytes(None),
            ];
            let text = table::columns(width, &cells, &WIDTHS).concat();
            Line::styled(text, Style::new().fg(palette::MUTED))
        }
    }
}

/// The cells of a cgroup: its numbers, with its trend and its limit among them.
fn unit_cells(view: &CgroupView, unit: &UnitUsage, name: String) -> [String; 8] {
    let numbers = cells::row(unit);
    let trend = sparkline::draw(view.trends.of(unit), TREND_WIDTH, TREND_BUCKET);
    let [_, cpu, memory, tasks, read, write] = numbers;
    [
        name,
        cpu,
        trend,
        memory,
        cells::bytes(memory_limit(unit)),
        tasks,
        read,
        write,
    ]
}

/// The memory a unit is held to: the hard limit if it has one, else the soft one.
fn memory_limit(unit: &UnitUsage) -> Option<u64> {
    unit.limits.memory_max.or(unit.limits.memory_high)
}

/// The color the memory and the limit take as the memory nears the limit; none while it
/// is far from it, or when there is no limit.
fn proximity(used: Option<u64>, limit: Option<u64>) -> Option<Color> {
    let ratio = used? as f64 / limit?.max(1) as f64;
    match ratio {
        r if r >= AT_THE_LIMIT => Some(palette::BAD),
        r if r >= CLOSE => Some(palette::WARN),
        _ => None,
    }
}

/// The spans of column `at` of a cgroup row. The memory and the limit take the color of
/// how close the memory is to the limit. The trend colors its bars and nothing else: the
/// selected row is drawn reversed, and a colored blank would show as a solid block.
fn spans_of(at: usize, text: String, close: Option<Color>) -> Vec<Span<'static>> {
    match (at, close) {
        (TREND, _) => {
            let chars: Vec<char> = text.chars().collect();
            chars
                .chunk_by(|a, b| (*a == ' ') == (*b == ' '))
                .map(|run| {
                    let run: String = run.iter().collect();
                    match run.starts_with(' ') {
                        true => Span::raw(run),
                        false => Span::styled(run, Style::new().fg(palette::ACCENT)),
                    }
                })
                .collect()
        }
        (MEMORY | LIMIT, Some(color)) => vec![Span::styled(text, Style::new().fg(color))],
        _ => vec![Span::raw(text)],
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod columns_tests;
