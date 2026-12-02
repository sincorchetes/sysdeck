//! Drawing the Sensors panel: the list grouped by chip on the left, and on the right how the
//! one under the cursor has gone, as a graph with its lowest, highest and average.

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Paragraph, Sparkline},
};
use rust_i18n::t;
use sysdeck_panel::palette;

use crate::{
    model::{Kind, Sensor},
    panel::SensorsPanel,
};

/// How tall the graph is, at most, in rows of the terminal.
const GRAPH_ROWS: u16 = 8;

pub fn draw(panel: &mut SensorsPanel, frame: &mut Frame, area: Rect) {
    let [body, foot] = Layout::vertical([Constraint::Min(0), Constraint::Length(1)]).areas(area);
    let [list, detail] =
        Layout::horizontal([Constraint::Percentage(48), Constraint::Percentage(52)]).areas(body);
    if panel.snapshot.is_none() {
        frame.render_widget(Paragraph::new(muted(&t!("loading"))), body);
    } else if panel.visible().is_empty() {
        frame.render_widget(Paragraph::new(muted(&t!("none"))), body);
    } else {
        let (lines, cursor_line) = rows(panel);
        panel.scroll.reveal(cursor_line, usize::from(list.height));
        panel.scroll.show(frame, list, lines);
        draw_detail(panel, frame, detail);
    }
    frame.render_widget(Paragraph::new(footer(panel)), foot);
}

/// The lines of the list, a heading for each chip, and the line the cursor is on.
fn rows(panel: &SensorsPanel) -> (Vec<Line<'static>>, usize) {
    let (mut lines, mut cursor_line, mut chip) = (vec![], 0, None::<&str>);
    let cursor = panel.cursor();
    for (at, sensor) in panel.visible().into_iter().enumerate() {
        if chip != Some(sensor.chip.as_str()) {
            chip = Some(sensor.chip.as_str());
            lines.push(Line::styled(
                format!(" {}", sensor.chip),
                Style::new()
                    .fg(palette::muted())
                    .add_modifier(Modifier::BOLD),
            ));
        }
        let line = Line::from(vec![
            Span::styled(
                format!("   {:<22}", fit(&sensor.label, 22)),
                Style::new().fg(palette::text()),
            ),
            Span::styled(
                format!("{:>9} {}", value(sensor), sensor.kind.unit()),
                Style::new().fg(color(sensor)),
            ),
        ]);
        if at == cursor {
            cursor_line = lines.len();
            lines.push(line.style(Style::new().bg(palette::surface())));
        } else {
            lines.push(line);
        }
    }
    (lines, cursor_line)
}

fn draw_detail(panel: &SensorsPanel, frame: &mut Frame, area: Rect) {
    let Some(sensor) = panel.current() else {
        return;
    };
    let mut lines = vec![
        Line::styled(
            format!(" {} \u{b7} {}", sensor.chip, sensor.label),
            Style::new()
                .fg(palette::accent())
                .add_modifier(Modifier::BOLD),
        ),
        Line::styled(
            format!(" {} {}", value(sensor), sensor.kind.unit()),
            Style::new().fg(color(sensor)).add_modifier(Modifier::BOLD),
        ),
    ];
    if let Some((low, high, average)) = panel.history.summary(&sensor.id) {
        let unit = sensor.kind.unit();
        lines.push(muted(&t!(
            "summary",
            low = number(sensor.kind, low),
            high = number(sensor.kind, high),
            average = number(sensor.kind, average),
            unit = unit
        )));
    }
    for (key, limit) in [
        ("limit_high", sensor.high),
        ("limit_critical", sensor.critical),
    ] {
        if let Some(limit) = limit {
            lines.push(muted(&t!(
                key,
                value = number(sensor.kind, limit),
                unit = sensor.kind.unit()
            )));
        }
    }
    if let Some(fan) = panel.fan() {
        let state = match (fan.by_hand(), fan.percent) {
            (true, Some(percent)) => t!("fan_by_hand", percent = percent),
            _ => t!("fan_chip"),
        };
        lines.push(muted(&state));
        if let Some(curve) = panel.curve_of_fan() {
            lines.push(muted(&t!("fan_follows", curve = curve)));
        }
        lines.push(muted(&t!("fan_hint")));
    }
    if let Some(limit) = panel.limit_line() {
        lines.push(muted(&limit));
        lines.push(muted(&t!("limit_hint")));
    }
    let used = u16::try_from(lines.len()).unwrap_or(u16::MAX) + 1;
    let [text, graph] =
        Layout::vertical([Constraint::Length(used), Constraint::Min(0)]).areas(area);
    frame.render_widget(Paragraph::new(lines), text);
    let graph = Rect {
        height: graph.height.min(GRAPH_ROWS),
        ..graph
    };
    let (data, max) = scaled(
        &panel.history.series(&sensor.id),
        usize::from(graph.width.saturating_sub(2)),
    );
    frame.render_widget(
        Sparkline::default()
            .data(&data)
            .max(max)
            .style(Style::new().fg(palette::accent())),
        Rect {
            x: graph.x + 1,
            width: graph.width.saturating_sub(2),
            ..graph
        },
    );
}

/// The last `width` readings as the whole numbers a graph is drawn from, each a distance
/// from the lowest, and the highest of them.
pub(crate) fn scaled(series: &[f64], width: usize) -> (Vec<u64>, u64) {
    let tail = &series[series.len().saturating_sub(width)..];
    let low = tail.iter().copied().fold(f64::MAX, f64::min);
    let high = tail.iter().copied().fold(f64::MIN, f64::max);
    let range = (high - low).max(f64::EPSILON);
    // A flat line is drawn at the bottom of the graph, not as a full bar.
    let steps = if (high - low).abs() < f64::EPSILON {
        0.0
    } else {
        1000.0
    };
    (
        tail.iter()
            .map(|v| ((v - low) / range * steps) as u64)
            .collect(),
        1000,
    )
}

fn footer(panel: &SensorsPanel) -> Line<'static> {
    if let Some((text, good)) = &panel.notice {
        let color = if *good {
            palette::good()
        } else {
            palette::bad()
        };
        return Line::styled(format!(" {}", sanitize(text)), Style::new().fg(color));
    }
    let mut parts = vec![];
    if let Some(name) = panel.snapshot.as_ref().and_then(|s| s.scheduler.as_deref()) {
        parts.push(t!("scheduler", name = fit(name, 40)).into_owned());
    }
    parts.push(match panel.filter {
        Some(kind) => t!("filter_kind", kind = kind_name(kind)).into_owned(),
        None => t!("filter_all").into_owned(),
    });
    if panel.paused {
        parts.push(t!("paused").into_owned());
    }
    muted(&parts.join("  \u{b7}  "))
}

fn kind_name(kind: Kind) -> String {
    match kind {
        Kind::Temperature => t!("kind_temperature"),
        Kind::Fan => t!("kind_fan"),
        Kind::Voltage => t!("kind_voltage"),
        Kind::Current => t!("kind_current"),
        Kind::Power => t!("kind_power"),
        Kind::Frequency => t!("kind_frequency"),
        Kind::Load => t!("kind_load"),
    }
    .into_owned()
}

fn value(sensor: &Sensor) -> String {
    number(sensor.kind, sensor.value)
}

/// A reading with the digits that mean something for its kind.
pub(crate) fn number(kind: Kind, value: f64) -> String {
    match kind {
        Kind::Voltage => format!("{value:.3}"),
        Kind::Current => format!("{value:.2}"),
        Kind::Temperature | Kind::Power => format!("{value:.1}"),
        Kind::Fan | Kind::Frequency | Kind::Load => format!("{value:.0}"),
    }
}

/// Red past the critical limit, yellow past the high one.
fn color(sensor: &Sensor) -> ratatui::style::Color {
    match (sensor.critical, sensor.high) {
        (Some(critical), _) if sensor.value >= critical => palette::bad(),
        (_, Some(high)) if sensor.value >= high => palette::warn(),
        _ => palette::text(),
    }
}

fn fit(text: &str, width: usize) -> String {
    text.chars().take(width).collect()
}

fn muted(text: &str) -> Line<'static> {
    Line::styled(format!(" {text}"), Style::new().fg(palette::muted()))
}
/// A text from the bus: control characters are not drawn.
fn sanitize(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
}

#[cfg(test)]
mod tests;
