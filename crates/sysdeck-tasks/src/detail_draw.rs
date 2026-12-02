//! The detail view's lines: the process's fields, then its CPU and memory graphs.

use ratatui::{
    style::{Modifier, Style},
    text::Line,
};
use rust_i18n::t;
use sysdeck_panel::{human_bytes, palette};

use crate::{cpu_graph::GRAPH_ROWS, detail::Detail, graph, history::History, meters::level};

/// Width of the field names before their values.
const LABEL: usize = 10;
const MISSING: &str = "-";
/// One whole core, the least the CPU graph spans, as in the process table.
const FULL_CORE: f64 = 100.0;

pub fn lines(detail: &Detail, width: usize) -> Vec<Line<'static>> {
    let process = &detail.latest.process;
    let mut title = t!("detail.title", pid = process.pid, name = process.name).into_owned();
    if detail.gone {
        title.push_str(&format!(" · {}", t!("detail.gone")));
    }
    let mut lines = vec![Line::styled(
        title,
        Style::new()
            .fg(palette::accent())
            .add_modifier(Modifier::BOLD),
    )];
    lines.extend(fields(detail));
    lines.push(Line::default());
    lines.extend(block(
        cpu_title(&detail.cpu),
        &detail.cpu,
        peak(&detail.cpu).max(FULL_CORE),
        width,
        level,
    ));
    lines.push(Line::default());
    lines.extend(block(
        memory_title(&detail.memory),
        &detail.memory,
        peak(&detail.memory).max(1.0),
        width,
        |_| palette::accent(),
    ));
    lines
}

fn fields(detail: &Detail) -> Vec<Line<'static>> {
    let process = &detail.latest.process;
    let rows = [
        (t!("field.user"), process.user.clone()),
        (t!("field.state"), process.state.to_string()),
        (t!("field.parent"), process.parent.to_string()),
        (t!("field.threads"), process.threads.to_string()),
        (
            t!("field.unit"),
            process.unit.clone().unwrap_or_else(|| MISSING.to_owned()),
        ),
        (t!("field.command"), process.command.clone()),
    ];
    rows.into_iter()
        .map(|(label, value)| Line::from(format!("{label:<LABEL$}{value}")))
        .collect()
}

/// A title line, then the graph under it.
fn block(
    title: String,
    history: &History,
    max: f64,
    width: usize,
    paint: fn(f64) -> ratatui::style::Color,
) -> Vec<Line<'static>> {
    let mut lines = vec![Line::styled(title, Style::new().fg(palette::muted()))];
    lines.extend(graph::lines(
        history.values(),
        max,
        width,
        GRAPH_ROWS,
        paint,
    ));
    lines
}

fn cpu_title(history: &History) -> String {
    let percent = |value: f64| format!("{value:.1}");
    t!(
        "detail.cpu",
        now = percent(history.latest().unwrap_or_default()),
        peak = percent(peak(history))
    )
    .into_owned()
}

fn memory_title(history: &History) -> String {
    let bytes = |value: f64| human_bytes(value as u64);
    t!(
        "detail.memory",
        now = bytes(history.latest().unwrap_or_default()),
        peak = bytes(peak(history))
    )
    .into_owned()
}

fn peak(history: &History) -> f64 {
    history.values().iter().copied().fold(0.0, f64::max)
}

#[cfg(test)]
mod tests;
