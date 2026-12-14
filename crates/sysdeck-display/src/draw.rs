//! Drawing the Display panel: the screens and the keyboard lights, each with a bar.

use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
};
use rust_i18n::t;
use sysdeck_panel::{Load, palette};

use crate::{
    model::{Device, Subsystem},
    panel::DisplayPanel,
    screens,
};

/// The widest a bar is drawn.
const BAR: usize = 30;

pub fn draw(panel: &DisplayPanel, frame: &mut Frame, area: Rect) {
    let monitors = screens::draw::lines(&panel.screens, panel.monitor());
    let mut row_lines = vec![];
    let mut lines = match &panel.status {
        Load::Idle | Load::Loading => vec![muted(&t!("loading"))],
        Load::Failed(error) => vec![bad(&t!("unavailable", error = error))],
        Load::Ready(devices) if devices.is_empty() && monitors.is_empty() => {
            vec![muted(&t!("none"))]
        }
        Load::Ready(devices) => {
            let (lines, rows) = device_lines(panel, devices);
            row_lines = rows;
            lines
        }
    };
    if !lines.is_empty() && !monitors.is_empty() {
        lines.push(Line::raw(""));
    }
    lines.extend(monitors);
    if !lines.is_empty() {
        lines.push(Line::raw(""));
    }
    lines.extend(panel.color.lines());
    frame.render_widget(Paragraph::new(lines), area);
    sysdeck_panel::click::lines_of_rows(area, 0, &row_lines, panel.selected);
    if let Some((_, form)) = &panel.screens.form {
        form.draw(frame, area);
    }
    if let Some(form) = &panel.color.form {
        form.draw(frame, area);
    }
}

/// The lines of the lights and the line each of them is on.
fn device_lines(panel: &DisplayPanel, devices: &[Device]) -> (Vec<Line<'static>>, Vec<usize>) {
    let mut lines = vec![];
    let mut row_lines = vec![];
    let mut shown: Option<Subsystem> = None;
    for (at, device) in devices.iter().enumerate() {
        if shown != Some(device.subsystem) {
            if shown.is_some() {
                lines.push(Line::raw(""));
            }
            lines.push(heading(&match device.subsystem {
                Subsystem::Backlight => t!("backlight_title"),
                Subsystem::Leds => t!("keyboard_title"),
            }));
            shown = Some(device.subsystem);
        }
        row_lines.push(lines.len());
        lines.push(row(device, at == panel.selected));
    }
    if let Some(notice) = &panel.notice {
        lines.push(Line::raw(""));
        lines.push(bad(notice));
    } else if panel.pending > 0 {
        lines.push(Line::raw(""));
        lines.push(muted(&t!("working")));
    }
    (lines, row_lines)
}

/// `████████░░░░` for a percent.
fn bar(percent: u32) -> String {
    let filled = BAR * usize::try_from(percent.min(100)).unwrap_or(100) / 100;
    format!(
        "{}{}",
        "\u{2588}".repeat(filled),
        "\u{2591}".repeat(BAR - filled)
    )
}

fn row(device: &Device, selected: bool) -> Line<'static> {
    let name = if device.kind.is_empty() {
        device.name.clone()
    } else {
        format!("{} ({})", device.name, device.kind)
    };
    let line = Line::from(vec![
        Span::styled(format!("  {name:<34}"), Style::new().fg(palette::text())),
        Span::styled(bar(device.percent()), Style::new().fg(palette::accent())),
        Span::styled(
            format!("  {:>3} %", device.percent()),
            Style::new()
                .fg(palette::text())
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!("  {}/{}", device.value, device.max),
            Style::new().fg(palette::muted()),
        ),
    ]);
    if selected {
        line.style(Style::new().bg(palette::surface()))
    } else {
        line
    }
}

fn heading(text: &str) -> Line<'static> {
    Line::styled(
        text.to_owned(),
        Style::new()
            .fg(palette::accent())
            .add_modifier(Modifier::BOLD),
    )
}

fn muted(text: &str) -> Line<'static> {
    Line::styled(text.to_owned(), Style::new().fg(palette::muted()))
}

fn bad(text: &str) -> Line<'static> {
    Line::styled(text.to_owned(), Style::new().fg(palette::bad()))
}

#[cfg(test)]
mod tests;
