//! The htop-style meters above the table: one bar per core, then memory and swap,
//! then the load average and uptime.

use ratatui::{
    style::{Color, Style},
    text::{Line, Span},
};
use rust_i18n::t;
use sysdeck_core::host::HostUsage;
use sysdeck_panel::{Load, human_bytes, human_duration, palette};

use crate::{net_meter, pressure_meter};

/// Width of the label before the `[`, so the bars line up.
const LABEL: usize = 3;
const MIN_METER_WIDTH: usize = 30;
const MAX_COLUMNS: usize = 4;
const GAP: usize = 2;

/// The lines to show for the machine, none until its first reading arrives.
pub fn lines(host: &Load<HostUsage>, width: usize) -> Vec<Line<'static>> {
    match host {
        Load::Idle | Load::Loading => vec![],
        Load::Failed(reason) => vec![Line::styled(
            t!("host_error", reason = reason).into_owned(),
            Style::new().fg(palette::muted()),
        )],
        Load::Ready(host) => ready(host, width),
    }
}

fn ready(host: &HostUsage, width: usize) -> Vec<Line<'static>> {
    let columns = (width / MIN_METER_WIDTH).clamp(1, MAX_COLUMNS);
    let meter_width = width.saturating_sub(GAP * (columns - 1)) / columns;
    let cores = host
        .cores
        .iter()
        .enumerate()
        .map(|(i, percent)| core_meter(i + 1, *percent, meter_width))
        .collect();
    let memory = vec![
        memory_meter(
            t!("meter.memory").into_owned(),
            host.memory.used(),
            host.memory.total,
            meter_width,
        ),
        memory_meter(
            t!("meter.swap").into_owned(),
            host.memory.swap_used(),
            host.memory.swap_total,
            meter_width,
        ),
    ];
    let mut lines = grid(cores, columns);
    lines.extend(grid(memory, columns));
    lines.push(summary(host));
    lines.extend(pressure_meter::line(&host.pressure));
    lines.extend(net_meter::line(&host.net));
    lines
}

/// Lays the meters out `columns` to a row.
fn grid(meters: Vec<Vec<Span<'static>>>, columns: usize) -> Vec<Line<'static>> {
    meters
        .chunks(columns)
        .map(|row| {
            let spans = row
                .iter()
                .cloned()
                .reduce(|mut joined, next| {
                    joined.push(Span::raw(" ".repeat(GAP)));
                    joined.extend(next);
                    joined
                })
                .unwrap_or_default();
            Line::from(spans)
        })
        .collect()
}

fn core_meter(number: usize, percent: Option<f64>, width: usize) -> Vec<Span<'static>> {
    let text = percent.map_or_else(|| "-".to_owned(), |p| format!("{p:.1}%"));
    meter(number.to_string(), percent.map(|p| p / 100.0), text, width)
}

fn memory_meter(label: String, used: u64, total: u64, width: usize) -> Vec<Span<'static>> {
    let fraction = (total > 0).then(|| used as f64 / total as f64);
    let text = format!("{}/{}", human_bytes(used), human_bytes(total));
    meter(label, fraction, text, width)
}

fn summary(host: &HostUsage) -> Line<'static> {
    let load = |value: f64| format!("{value:.2}");
    Line::styled(
        t!(
            "summary",
            one = load(host.load.one),
            five = load(host.load.five),
            fifteen = load(host.load.fifteen),
            uptime = human_duration(host.uptime)
        )
        .into_owned(),
        Style::new().fg(palette::muted()),
    )
}

/// `label[|||||     text]`: the bar fills `fraction` of the inside and the text is
/// right-aligned over it, dropped when it does not fit.
fn meter(label: String, fraction: Option<f64>, text: String, width: usize) -> Vec<Span<'static>> {
    let inner = width.saturating_sub(LABEL + 2);
    let fraction = fraction.unwrap_or(0.0).clamp(0.0, 1.0);
    let filled = (fraction * inner as f64).round() as usize;
    let mut cells: Vec<char> = (0..inner)
        .map(|i| if i < filled { '|' } else { ' ' })
        .collect();
    let text: Vec<char> = text.chars().collect();
    if text.len() <= inner {
        cells[inner - text.len()..].copy_from_slice(&text);
    }
    let bar: String = cells[..filled].iter().collect();
    let rest: String = cells[filled..].iter().collect();
    let frame = Style::new().fg(palette::accent());
    vec![
        Span::styled(format!("{label:>LABEL$}["), frame),
        Span::styled(bar, Style::new().fg(level(fraction))),
        Span::styled(rest, Style::new().fg(palette::text())),
        Span::styled("]", frame),
    ]
}

pub(crate) fn level(fraction: f64) -> Color {
    match fraction {
        f if f < 0.5 => palette::good(),
        f if f < 0.8 => palette::warn(),
        _ => palette::bad(),
    }
}

#[cfg(test)]
mod tests;
