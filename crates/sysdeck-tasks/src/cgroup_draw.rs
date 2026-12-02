//! The lines of the cgroup tree: the sort line, the column names and one row per cgroup
//! or process, indented by how deep it sits.
//!
//! Next to the CPU of a cgroup goes its trend over the last minutes, next to its memory the
//! limit it has (colored when the memory gets close to it), and after them how fast it
//! reads and writes the disk and sends and receives over the network. Which of those
//! columns are shown depends on the width, see [`crate::cgroup_layout`].

use ratatui::{
    style::{Color, Modifier, Style},
    text::{Line, Span},
};
use rust_i18n::t;
use sysdeck_core::{host::process::ProcessUsage, usage::UnitUsage};
use sysdeck_panel::{Load, palette};

use crate::{
    cells,
    cgroup_layout::{CELLS, LIMIT, Layout, MEMORY, TREND, TREND_WIDTH},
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

/// Readings to each bar of the trend: at one every three seconds, ten make thirty seconds.
const TREND_BUCKET: usize = 10;

/// From this much of its limit a unit's memory is worth a look, and from this it is about
/// to hit it.
const CLOSE: f64 = 0.8;
const AT_THE_LIMIT: f64 = 0.95;

/// The lines above the table: the sort line, what is said about the processes and the
/// user's systemd, and the column names once there is something to name them for.
pub fn head(
    view: &CgroupView,
    processes: &ProcessView,
    layout: Layout,
    width: usize,
) -> Vec<Line<'static>> {
    let mut lines = vec![Line::styled(
        summary(view, processes),
        Style::new().fg(palette::muted()),
    )];
    if view.show_processes
        && let Some(note) = &processes.note
    {
        lines.push(Line::styled(
            scope_note_text(note),
            Style::new().fg(palette::warn()),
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
                Style::new().fg(palette::warn()),
            ));
        }
        if !reading.units.is_empty() {
            let names = layout.pick(&header());
            lines.push(Line::styled(
                table::columns(width, &names, &layout.widths()).concat(),
                Style::new()
                    .fg(palette::accent())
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
        if view.only_active {
            text.push_str(&format!(" · {}", t!("cgroup_active_only")));
        }
        if processes.editing || !view.filter.is_empty() {
            let cursor = if processes.editing { "▏" } else { "" };
            let typed = format!("{}{cursor}", view.filter);
            text.push_str(&format!(" · {}", t!("filter_label", text = typed)));
        }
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

pub fn body(
    view: &CgroupView,
    processes: &[ProcessUsage],
    layout: Layout,
    width: usize,
) -> Vec<Line<'static>> {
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
            if rows.is_empty() {
                let nothing = if view.filter.is_empty() {
                    t!("cgroup_idle")
                } else {
                    t!("cgroup_no_match")
                };
                return vec![Line::from(nothing.into_owned())];
            }
            let selected = view.selected_index(rows.len());
            let highlight = Style::new().add_modifier(Modifier::REVERSED);
            rows.iter()
                .enumerate()
                .map(|(at, row)| {
                    let line = row_line(view, row, layout, width);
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

/// The column names of a full row: the services', with a trend and a limit among them, and
/// the first one not a service.
fn header() -> [String; CELLS] {
    let [_, cpu, memory, tasks, read, write, net_in, net_out] = cells::header();
    [
        t!("col.cgroup").into_owned(),
        cpu,
        t!("col.trend").into_owned(),
        memory,
        t!("col.limit").into_owned(),
        tasks,
        read,
        write,
        net_in,
        net_out,
    ]
}

/// One row as a line: a cgroup in the normal color, a process muted.
fn row_line(view: &CgroupView, row: &Row, layout: Layout, width: usize) -> Line<'static> {
    let indent = " ".repeat(row.depth * INDENT);
    let widths = layout.widths();
    match row.item {
        Item::Unit(unit) => {
            let marker = match (row.has_children, view.is_folded(unit)) {
                (false, _) => LEAF,
                (true, true) => FOLDED,
                (true, false) => UNFOLDED,
            };
            let name = format!("{indent}{marker}{}", unit_name::pretty(&unit.name));
            let cells = layout.pick(&unit_cells(view, unit, name));
            let close = proximity(unit.memory_bytes, memory_limit(unit));
            let columns = table::columns(width, &cells, &widths);
            Line::from(
                columns
                    .into_iter()
                    .enumerate()
                    .flat_map(|(at, text)| spans_of(layout.cell_at(at), text, close))
                    .collect::<Vec<_>>(),
            )
        }
        Item::Process(usage) => {
            let process = &usage.process;
            let name = format!("{indent}{LEAF}{} {}", process.pid, process.name);
            let missing = cells::bytes(None);
            let full = [
                name,
                cells::percent(usage.cpu_percent),
                String::new(),
                cells::bytes(Some(process.resident_bytes)),
                missing.clone(),
                cells::count(Some(u64::from(process.threads))),
                missing.clone(),
                missing.clone(),
                missing.clone(),
                missing,
            ];
            let text = table::columns(width, &layout.pick(&full), &widths).concat();
            Line::styled(text, Style::new().fg(palette::muted()))
        }
    }
}

/// The cells of a cgroup: its numbers, with its trend and its limit among them.
fn unit_cells(view: &CgroupView, unit: &UnitUsage, name: String) -> [String; CELLS] {
    let [_, cpu, memory, tasks, read, write, net_in, net_out] = cells::row(unit);
    let trend = sparkline::draw(view.trends.of(unit), TREND_WIDTH, TREND_BUCKET);
    [
        name,
        cpu,
        trend,
        memory,
        cells::bytes(memory_limit(unit)),
        tasks,
        read,
        write,
        net_in,
        net_out,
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
        r if r >= AT_THE_LIMIT => Some(palette::bad()),
        r if r >= CLOSE => Some(palette::warn()),
        _ => None,
    }
}

/// The spans of cell `cell` of a cgroup row. The memory and the limit take the color of
/// how close the memory is to the limit. The trend colors its bars and nothing else: the
/// selected row is drawn reversed, and a colored blank would show as a solid block.
fn spans_of(cell: usize, text: String, close: Option<Color>) -> Vec<Span<'static>> {
    match (cell, close) {
        (TREND, _) => {
            let chars: Vec<char> = text.chars().collect();
            chars
                .chunk_by(|a, b| (*a == ' ') == (*b == ' '))
                .map(|run| {
                    let run: String = run.iter().collect();
                    match run.starts_with(' ') {
                        true => Span::raw(run),
                        false => Span::styled(run, Style::new().fg(palette::accent())),
                    }
                })
                .collect()
        }
        (MEMORY | LIMIT, Some(color)) => vec![Span::styled(text, Style::new().fg(color))],
        _ => vec![Span::raw(text)],
    }
}

/// Width left for the name in a tree `total` columns wide, in the layout it gets.
pub fn name_width(total: u16) -> (Layout, usize) {
    let layout = Layout::for_width(total);
    (layout, layout.name_width(total))
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod columns_tests;
