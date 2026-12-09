//! Drawing the Sensors panel: the list grouped by chip on the left, and on the right how the
//! one under the cursor has gone, as a graph with its lowest, highest and average.

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph, RenderDirection, Sparkline},
};
use rust_i18n::t;
use sysdeck_panel::palette;

use crate::{
    model::{Kind, Sensor},
    panel::SensorsPanel,
};

/// The least a point of a graph is drawn at, in thousandths of its height.
const BASELINE: u64 = 10;

/// Cells of the bar that sits between the name of a sensor and its value.
const BAR: usize = 12;

/// A box with a muted border, as the blocks of a monitor have.
fn framed(title: Option<String>) -> Block<'static> {
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::new().fg(palette::muted()));
    match title {
        Some(title) => block.title(Span::styled(
            format!(" {title} "),
            Style::new()
                .fg(palette::accent())
                .add_modifier(Modifier::BOLD),
        )),
        None => block,
    }
}

pub fn draw(panel: &mut SensorsPanel, frame: &mut Frame, area: Rect) {
    let [body, foot] = Layout::vertical([Constraint::Min(0), Constraint::Length(1)]).areas(area);
    let [list, detail] =
        Layout::horizontal([Constraint::Percentage(48), Constraint::Percentage(52)]).areas(body);
    let inner = framed(None).inner(list);
    if panel.snapshot.is_some() && !panel.visible().is_empty() {
        frame.render_widget(framed(None), list);
    }
    let list = inner;
    if panel.snapshot.is_none() {
        frame.render_widget(Paragraph::new(muted(&t!("loading"))), body);
    } else if panel.visible().is_empty() {
        frame.render_widget(Paragraph::new(muted(&t!("none"))), body);
    } else {
        let (lines, cursor_line, row_lines) = rows(panel);
        panel.scroll.reveal(cursor_line, usize::from(list.height));
        let cursor = panel.cursor();
        panel
            .scroll
            .show_rows(frame, list, lines, &row_lines, cursor);
        draw_detail(panel, frame, detail);
    }
    frame.render_widget(Paragraph::new(footer(panel)), foot);
}

/// The lines of the list, a heading for each chip, the line the cursor is on and the line each
/// sensor is on.
fn rows(panel: &SensorsPanel) -> (Vec<Line<'static>>, usize, Vec<usize>) {
    let (mut lines, mut cursor_line, mut chip) = (vec![], 0, None::<&str>);
    let mut row_lines = vec![];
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
        let fraction = fraction(sensor, panel.history.summary(&sensor.id).map(|s| s.1));
        let mut spans = vec![Span::styled(
            format!("   {:<20} ", fit(&sensor.label, 20)),
            Style::new().fg(palette::text()),
        )];
        spans.extend(bar(fraction, BAR, bar_color(sensor)));
        spans.push(Span::styled(
            format!(" {:>8} {}", value(sensor), sensor.kind.unit()),
            Style::new().fg(color(sensor)),
        ));
        let line = Line::from(spans);
        row_lines.push(lines.len());
        if at == cursor {
            cursor_line = lines.len();
            lines.push(line.style(Style::new().bg(palette::surface())));
        } else {
            lines.push(line);
        }
    }
    (lines, cursor_line, row_lines)
}

fn draw_detail(panel: &SensorsPanel, frame: &mut Frame, area: Rect) {
    let Some(sensor) = panel.current() else {
        return;
    };
    let block = framed(Some(format!("{} \u{b7} {}", sensor.chip, sensor.label)));
    let area = {
        let inner = block.inner(area);
        frame.render_widget(block, area);
        inner
    };
    let fraction = fraction(sensor, panel.history.summary(&sensor.id).map(|s| s.1));
    let mut gauge = vec![Span::styled(
        format!(" {:>8} {}  ", value(sensor), sensor.kind.unit()),
        Style::new().fg(color(sensor)).add_modifier(Modifier::BOLD),
    )];
    let width = usize::from(area.width).saturating_sub(16).max(4);
    gauge.extend(bar(fraction, width, bar_color(sensor)));
    let mut lines = vec![Line::from(gauge)];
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
    let block = framed(Some(t!("history").into_owned()));
    let inner = block.inner(graph);
    frame.render_widget(block, graph);
    let ceiling = scale_of(sensor, panel.history.summary(&sensor.id).map(|s| s.1));
    let (mut data, max) = scaled(
        &panel.history.series(&sensor.id),
        usize::from(inner.width),
        ceiling,
    );
    // Newest at the right edge, as a monitor draws it: the line grows from there to the left.
    data.reverse();
    frame.render_widget(
        Sparkline::default()
            .data(&data)
            .max(max)
            .direction(RenderDirection::RightToLeft)
            .style(Style::new().fg(palette::accent())),
        inner,
    );
}

/// What a full bar or graph stands for: the limit where the driver gives one, 100 for a load or
/// a temperature without one, or else the highest reading kept.
fn scale_of(sensor: &Sensor, highest: Option<f64>) -> f64 {
    match sensor.kind {
        Kind::Load => 100.0,
        _ => sensor.critical.or(sensor.high).unwrap_or_else(|| {
            if sensor.kind == Kind::Temperature {
                100.0
            } else {
                highest.unwrap_or(sensor.value).max(sensor.value)
            }
        }),
    }
}

/// How far the reading is along its scale, from 0 to 1.
fn fraction(sensor: &Sensor, highest: Option<f64>) -> f64 {
    let scale = scale_of(sensor, highest);
    if scale <= 0.0 || !sensor.value.is_finite() {
        return 0.0;
    }
    (sensor.value / scale).clamp(0.0, 1.0)
}

/// A bar of `width` cells, filled up to `fraction`.
fn bar(fraction: f64, width: usize, fill: ratatui::style::Color) -> Vec<Span<'static>> {
    let filled = ((fraction * width as f64).round() as usize).min(width);
    vec![
        Span::styled("\u{2501}".repeat(filled), Style::new().fg(fill)),
        Span::styled(
            "\u{2500}".repeat(width - filled),
            Style::new().fg(palette::surface()),
        ),
    ]
}

/// Red past the critical limit, yellow past the high one, else green for what heats and works,
/// the accent for the rest.
fn bar_color(sensor: &Sensor) -> ratatui::style::Color {
    match color(sensor) {
        c if c == palette::text() => match sensor.kind {
            Kind::Temperature | Kind::Power | Kind::Load => palette::good(),
            _ => palette::accent(),
        },
        c => c,
    }
}

/// The last `width` readings as the whole numbers a graph is drawn from: each is its share of
/// `ceiling` (or of the highest reading, if that is more) in thousandths, so a graph starts at
/// zero like the bars do and a wobble of a degree does not look like a climb.
pub(crate) fn scaled(series: &[f64], width: usize, ceiling: f64) -> (Vec<u64>, u64) {
    let tail = &series[series.len().saturating_sub(width)..];
    let high = tail
        .iter()
        .copied()
        .fold(ceiling.max(f64::EPSILON), f64::max);
    (
        tail.iter()
            // Never less than a thin line, so a reading of zero is still drawn.
            .map(|v| ((v.max(0.0) / high * 1000.0) as u64).max(BASELINE))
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
