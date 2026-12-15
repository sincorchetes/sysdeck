//! The detail of the sensor under the cursor: its reading, its graph and its limits.

use super::*;

pub(super) fn draw_detail(panel: &SensorsPanel, frame: &mut Frame, area: Rect) {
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
