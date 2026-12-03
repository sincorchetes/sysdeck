//! Drawing the System panel: what the machine is, its clock and its language.

use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
};
use rust_i18n::t;
use sysdeck_core::system_settings::utc_text;
use sysdeck_panel::{Load, palette};

use crate::{
    model::{Host, Locale, Snapshot, Time},
    panel::{Row, SystemPanel},
};

pub fn draw(panel: &mut SystemPanel, frame: &mut Frame, area: Rect) {
    let lines = match &panel.status {
        Load::Idle | Load::Loading => vec![muted(&t!("loading"))],
        Load::Failed(error) => vec![bad(&t!("failed", error = error))],
        Load::Ready(_) => ready(panel, area),
    };
    frame.render_widget(Paragraph::new(lines), area);
}

fn ready(panel: &mut SystemPanel, area: Rect) -> Vec<Line<'static>> {
    let Some(snapshot) = panel.snapshot().cloned() else {
        return vec![];
    };
    let mut lines = vec![];
    let mut hits = vec![];
    let cursor = panel.row();
    let mut put = |lines: &mut Vec<Line<'static>>, row: Row, value: Vec<Span<'static>>| {
        let at = Row::ALL.iter().position(|r| *r == row).unwrap_or(0);
        let y = area
            .y
            .saturating_add(u16::try_from(lines.len()).unwrap_or(u16::MAX));
        hits.push((y, at));
        lines.push(row_line(row, value, cursor == row));
    };
    lines.push(heading(&t!("machine_title")));
    if let Some(host) = &snapshot.host {
        lines.push(muted(&machine_line(host)));
        put(&mut lines, Row::Hostname, hostname_value(host));
        put(&mut lines, Row::Pretty, plain(none_if_empty(&host.pretty)));
    } else {
        lines.push(bad(&t!("no_hostnamed")));
    }
    lines.push(Line::raw(""));
    lines.push(heading(&t!("time_title")));
    if let Some(time) = &snapshot.time {
        lines.push(muted(&clock_line(time)));
        put(&mut lines, Row::Zone, plain(time.zone.clone()));
        put(&mut lines, Row::Ntp, ntp_value(time));
    } else {
        lines.push(bad(&t!("no_timedated")));
    }
    lines.push(Line::raw(""));
    lines.push(heading(&t!("language_title")));
    if let Some(locale) = &snapshot.locale {
        put(
            &mut lines,
            Row::Language,
            plain(none_if_empty(&locale.lang)),
        );
        put(&mut lines, Row::Keymap, keymap_value(locale));
    } else {
        lines.push(bad(&t!("no_localed")));
    }
    panel.hits = hits;
    lines.extend(footer(panel, &snapshot));
    lines
}

fn footer(panel: &SystemPanel, snapshot: &Snapshot) -> Vec<Line<'static>> {
    let mut lines = vec![];
    if snapshot.declarative {
        lines.push(Line::raw(""));
        lines.push(muted(&t!("declarative_note")));
    }
    if let Some(notice) = &panel.notice {
        lines.push(Line::raw(""));
        lines.push(bad(notice));
    } else if panel.pending > 0 {
        lines.push(Line::raw(""));
        lines.push(muted(&t!("working")));
    }
    lines
}

fn row_line(row: Row, value: Vec<Span<'static>>, under_cursor: bool) -> Line<'static> {
    let mut spans = vec![Span::styled(
        format!("   {:<20}", row.label()),
        Style::new().fg(palette::muted()),
    )];
    spans.extend(value);
    let line = Line::from(spans);
    if under_cursor {
        line.style(Style::new().bg(palette::surface()))
    } else {
        line
    }
}

fn plain(text: String) -> Vec<Span<'static>> {
    vec![Span::styled(text, Style::new().fg(palette::text()))]
}

fn none_if_empty(text: &str) -> String {
    if text.is_empty() {
        t!("none").into_owned()
    } else {
        text.to_owned()
    }
}

fn hostname_value(host: &Host) -> Vec<Span<'static>> {
    if host.static_name.is_empty() {
        let note = format!("  ({})", t!("transient"));
        return vec![
            Span::styled(host.hostname.clone(), Style::new().fg(palette::text())),
            Span::styled(note, Style::new().fg(palette::muted())),
        ];
    }
    plain(host.static_name.clone())
}

fn ntp_value(time: &Time) -> Vec<Span<'static>> {
    let (text, color) = match (time.can_ntp, time.ntp, time.synchronized) {
        (false, _, _) => (t!("ntp_none"), palette::muted()),
        (true, false, _) => (t!("ntp_off"), palette::muted()),
        (true, true, true) => (t!("ntp_synced"), palette::good()),
        (true, true, false) => (t!("ntp_waiting"), palette::warn()),
    };
    vec![Span::styled(
        text.into_owned(),
        Style::new().fg(color).add_modifier(Modifier::BOLD),
    )]
}

fn keymap_value(locale: &Locale) -> Vec<Span<'static>> {
    let mut spans = plain(none_if_empty(&locale.keymap));
    if !locale.x11_layout.is_empty() {
        let note = format!("  ({})", t!("x11_layout", layout = locale.x11_layout));
        spans.push(Span::styled(note, Style::new().fg(palette::muted())));
    }
    spans
}

/// What the machine is: the system, the kernel and the kind of machine.
fn machine_line(host: &Host) -> String {
    let parts = [
        host.os.clone(),
        if host.kernel.is_empty() {
            String::new()
        } else {
            format!("Linux {}", host.kernel)
        },
        host.chassis.clone(),
    ];
    format!(
        "   {}",
        parts
            .into_iter()
            .filter(|p| !p.is_empty())
            .collect::<Vec<_>>()
            .join(" \u{b7} ")
    )
}

/// The clock, in UTC (the zone is on the next line), and a warning when the hardware clock keeps
/// local time.
fn clock_line(time: &Time) -> String {
    let mut text = format!("   {}", utc_text(time.usec));
    if time.local_rtc {
        text.push_str(&format!("  \u{b7} {}", t!("local_rtc")));
    }
    text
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
