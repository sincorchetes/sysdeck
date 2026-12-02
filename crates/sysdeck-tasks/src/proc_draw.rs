//! The process view's lines: the sort and summary line, the column names and one row
//! per process, with the CPU colored by load.

use ratatui::{
    style::{Color, Modifier, Style},
    text::{Line, Span},
};
use rust_i18n::t;
use sysdeck_core::host::process::ProcessUsage;
use sysdeck_panel::{Load, human_bytes, human_rate, palette};

use crate::{
    nice_text,
    procs::{self, ProcSort, ProcessView, Row},
    scope::{Scope, ScopeNote},
    signal_text::outcome_line,
    table::fit,
};

/// Width of each column before the command: PID, USER, state, niceness, CPU, memory,
/// the disk read and write rates, threads, unit.
const WIDTHS: [usize; 10] = [7, 10, 1, 3, 6, 9, 10, 10, 4, 22];
const RIGHT: [bool; 10] = [
    true, false, false, true, true, true, true, true, true, false,
];
const STATE_COLUMN: usize = 2;
const CPU_COLUMN: usize = 4;
const MIN_COMMAND: usize = 10;
/// The disk read and write columns, which are left out of a narrow terminal.
const IO_COLUMNS: [usize; 2] = [6, 7];
/// What the command must have left for the disk columns to be worth showing.
const ROOM_FOR_COMMAND: usize = 20;
const INDENT: usize = 2;
const MISSING: &str = "-";

/// The two lines above the table.
pub fn head(view: &ProcessView, width: usize) -> Vec<Line<'static>> {
    let mut note = t!("sorted_by", key = sort_label(view.sort)).into_owned();
    note.push_str(&format!(" · {}", scope_label(view.scope)));
    if view.tree {
        note.push_str(&format!(" · {}", t!("tree")));
    }
    if view.editing || !view.filter.is_empty() {
        let cursor = if view.editing { "▏" } else { "" };
        let text = format!("{}{cursor}", view.filter);
        note.push_str(&format!(" · {}", t!("filter_label", text = text)));
    }
    if let Load::Ready(list) = &view.list {
        let (total, threads, running) = procs::totals(list);
        note.push_str(&format!(
            " · {}",
            t!(
                "proc_summary",
                total = total,
                threads = threads,
                running = running
            )
        ));
    }
    let mut lines = vec![Line::styled(note, Style::new().fg(palette::muted()))];
    if let Some(reason) = &view.note {
        lines.push(Line::styled(
            scope_note_text(reason),
            Style::new().fg(palette::warn()),
        ));
    }
    if let Some(outcome) = &view.outcome {
        lines.push(outcome_line(outcome));
    }
    if let Some(outcome) = &view.nice_outcome {
        lines.push(nice_text::outcome_line(outcome));
    }
    if matches!(&view.list, Load::Ready(list) if !list.is_empty()) {
        lines.push(Line::styled(
            header_text(width),
            Style::new()
                .fg(palette::accent())
                .add_modifier(Modifier::BOLD),
        ));
    }
    lines
}

pub fn body(view: &ProcessView, width: usize) -> Vec<Line<'static>> {
    match &view.list {
        Load::Idle | Load::Loading => vec![Line::from(t!("proc_loading").into_owned())],
        Load::Failed(reason) => vec![Line::from(t!("proc_error", reason = reason).into_owned())],
        Load::Ready(list) if list.is_empty() => vec![Line::from(t!("proc_empty").into_owned())],
        Load::Ready(list) => {
            let rows = procs::arrange(list, view.sort, view.tree, &view.filter);
            if rows.is_empty() {
                return vec![Line::from(t!("proc_no_match").into_owned())];
            }
            let selected = view.selected_index(rows.len());
            let highlight = Style::new().add_modifier(Modifier::REVERSED);
            rows.iter()
                .enumerate()
                .map(|(i, row)| match row_line(row, width) {
                    line if i == selected => line.patch_style(highlight),
                    line => line,
                })
                .collect()
        }
    }
}

fn header_text(width: usize) -> String {
    let names = [
        t!("pcol.pid"),
        t!("pcol.user"),
        t!("pcol.state"),
        t!("pcol.nice"),
        t!("pcol.cpu"),
        t!("pcol.memory"),
        t!("pcol.io_read"),
        t!("pcol.io_write"),
        t!("pcol.threads"),
        t!("pcol.unit"),
    ];
    let mut out = String::new();
    for (i, name) in names.iter().enumerate().filter(|(i, _)| shown(width, *i)) {
        out.push_str(&cell(name, i));
    }
    out.push_str(&fit(&t!("pcol.command"), command_width(width)));
    out
}

fn row_line(row: &Row, width: usize) -> Line<'static> {
    let process = &row.usage.process;
    let texts = [
        process.pid.to_string(),
        process.user.clone(),
        process.state.to_string(),
        process.nice.to_string(),
        row.usage
            .cpu_percent
            .map_or_else(|| MISSING.to_owned(), |p| format!("{p:.1}")),
        human_bytes(process.resident_bytes),
        io_cell(row.usage.io_rate.map(|io| io.read)),
        io_cell(row.usage.io_rate.map(|io| io.write)),
        process.threads.to_string(),
        process.unit.clone().unwrap_or_else(|| MISSING.to_owned()),
    ];
    let mut spans: Vec<Span<'static>> = texts
        .iter()
        .enumerate()
        .filter(|(i, _)| shown(width, *i))
        .map(|(i, text)| Span::styled(cell(text, i), column_style(i, row.usage)))
        .collect();
    let command = format!("{}{}", " ".repeat(row.depth * INDENT), process.command);
    spans.push(Span::raw(
        fit(&command, command_width(width)).trim_end().to_owned(),
    ));
    Line::from(spans)
}

/// One column's text padded to its width, plus the gap that follows it.
fn cell(text: &str, column: usize) -> String {
    let width = WIDTHS[column];
    let text = fit(text, width);
    let text = text.trim_end();
    if RIGHT[column] {
        format!("{text:>width$} ")
    } else {
        format!("{text:<width$} ")
    }
}

/// A rate, or a dash where there is none: the first reading, or a process of another user,
/// whose I/O only its owner may read.
fn io_cell(rate: Option<f64>) -> String {
    rate.map_or_else(|| MISSING.to_owned(), human_rate)
}

/// Whether `column` is shown at this width: the disk columns go first when the terminal
/// is too narrow to leave the command room.
fn shown(total: usize, column: usize) -> bool {
    !IO_COLUMNS.contains(&column) || total >= fixed_width(true) + ROOM_FOR_COMMAND
}

fn fixed_width(with_io: bool) -> usize {
    (0..WIDTHS.len())
        .filter(|column| with_io || !IO_COLUMNS.contains(column))
        .map(|column| WIDTHS[column] + 1)
        .sum()
}

fn command_width(total: usize) -> usize {
    let with_io = shown(total, IO_COLUMNS[0]);
    total.saturating_sub(fixed_width(with_io)).max(MIN_COMMAND)
}

fn column_style(column: usize, usage: &ProcessUsage) -> Style {
    match column {
        CPU_COLUMN => Style::new().fg(heat(usage.cpu_percent)),
        STATE_COLUMN => Style::new().fg(state_color(usage.process.state)),
        _ => Style::new(),
    }
}

/// Green when idle-ish, yellow when busy, red when a core or more is taken.
fn heat(percent: Option<f64>) -> Color {
    match percent {
        None => palette::muted(),
        Some(p) if p < 30.0 => palette::good(),
        Some(p) if p < 70.0 => palette::warn(),
        Some(_) => palette::bad(),
    }
}

fn state_color(state: char) -> Color {
    match state {
        'R' => palette::good(),
        'D' => palette::warn(),
        'Z' | 'T' | 't' => palette::bad(),
        _ => palette::muted(),
    }
}

pub(crate) fn scope_label(scope: Scope) -> String {
    match scope {
        Scope::Own => t!("scope.own").into_owned(),
        Scope::All => t!("scope.all").into_owned(),
    }
}

/// Why every process is not shown, and what to do about it.
pub(crate) fn scope_note_text(note: &ScopeNote) -> String {
    match note {
        ScopeNote::AuthenticationRequired => t!("scope_note.auth_required").into_owned(),
        ScopeNote::Denied => t!("scope_note.denied").into_owned(),
        ScopeNote::Unavailable => t!("scope_note.unavailable").into_owned(),
        ScopeNote::Failed(reason) => t!("scope_note.failed", reason = reason).into_owned(),
    }
}

fn sort_label(key: ProcSort) -> String {
    match key {
        ProcSort::Cpu => t!("sort.cpu").into_owned(),
        ProcSort::Memory => t!("sort.memory").into_owned(),
        ProcSort::Pid => t!("psort.pid").into_owned(),
        ProcSort::Io => t!("sort.io").into_owned(),
        ProcSort::Name => t!("sort.name").into_owned(),
    }
}

#[cfg(test)]
mod tests;
