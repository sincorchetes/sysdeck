//! Drawing the Firmware panel: `fwupd` daemon status, firmware-capable devices with upgrade
//! badges, configured LVFS remotes, and detailed attributes below.

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph},
};
use rust_i18n::t;
use sysdeck_panel::palette;

use crate::{
    backend::Trouble,
    model::{BATTERY_INVALID, DaemonInfo, FirmwareDevice, Remote, Snapshot, clean},
    panel::{FirmwarePanel, Row},
};

mod detail;

const NAME_W: usize = 32;
const VER_W: usize = 16;
const DETAIL_ROWS: u16 = 11;

pub fn draw(panel: &mut FirmwarePanel, frame: &mut Frame, area: Rect) {
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::new().fg(palette::muted()))
        .title(format!(" {} ", t!("title")));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let [list, detail_area, foot] = Layout::vertical([
        Constraint::Min(4),
        Constraint::Length(DETAIL_ROWS),
        Constraint::Length(1),
    ])
    .areas(inner);
    frame.render_widget(Paragraph::new(footer(panel)), foot);
    if let Some(trouble) = &panel.trouble {
        let text = Line::styled(trouble_text(trouble), Style::new().fg(palette::muted()));
        return frame.render_widget(Paragraph::new(text), list);
    }
    let Some(snapshot) = &panel.snapshot else {
        let text = Line::styled(
            t!("loading").into_owned(),
            Style::new().fg(palette::muted()),
        );
        return frame.render_widget(Paragraph::new(text), list);
    };
    let (lines, at, row_lines) = build_lines(panel, snapshot);
    panel.scroll.reveal(at, usize::from(list.height));
    let cursor = panel.cursor();
    panel
        .scroll
        .show_rows(frame, list, lines, &row_lines, cursor);
    if let Some(row) = panel.current() {
        let sep = Block::default()
            .borders(Borders::TOP)
            .border_style(Style::new().fg(palette::muted()));
        let inner = sep.inner(detail_area);
        frame.render_widget(sep, detail_area);
        frame.render_widget(Paragraph::new(detail::describe(row)), inner);
    }
}

fn footer(panel: &FirmwarePanel) -> Line<'static> {
    match &panel.notice {
        Some((text, ok)) => {
            let color = if *ok { palette::good() } else { palette::bad() };
            Line::styled(clean(text), Style::new().fg(color))
        }
        None => Line::styled(
            t!("keys_line").into_owned(),
            Style::new().fg(palette::muted()),
        ),
    }
}

/// The lines of the list, the line of the cursor and the line each row is on.
fn build_lines(
    panel: &FirmwarePanel,
    snapshot: &Snapshot,
) -> (Vec<Line<'static>>, usize, Vec<usize>) {
    let rows = panel.rows();
    let cursor = panel.cursor();
    let mut lines = vec![devices_header(&snapshot.daemon, snapshot.devices.len())];
    let mut at = 0;
    let mut row_lines = vec![];
    let mut remotes_headed = false;
    for (i, row) in rows.iter().enumerate() {
        if matches!(row, Row::Remote(_)) && !remotes_headed {
            remotes_headed = true;
            lines.push(Line::default());
            lines.push(Line::styled(
                format!(" {} ({})", t!("remotes_header"), snapshot.remotes.len()),
                Style::new()
                    .fg(palette::accent())
                    .add_modifier(Modifier::BOLD),
            ));
        }
        if i == cursor {
            at = lines.len();
        }
        let line = match row {
            Row::Device(d) => device_line(d),
            Row::Remote(r) => remote_line(r),
        };
        row_lines.push(lines.len());
        lines.push(if i == cursor {
            line.style(Style::new().add_modifier(Modifier::REVERSED))
        } else {
            line
        });
    }
    (lines, at, row_lines)
}

fn devices_header(daemon: &DaemonInfo, count: usize) -> Line<'static> {
    let mut spans = vec![Span::styled(
        format!(" {} ({count})  ", t!("devices_header")),
        Style::new()
            .fg(palette::accent())
            .add_modifier(Modifier::BOLD),
    )];
    if !daemon.version.is_empty() {
        spans.push(Span::styled(
            format!("fwupd {} ", daemon.version),
            Style::new().fg(palette::muted()),
        ));
    }
    if daemon.only_trusted {
        spans.push(badge(&t!("trusted_only"), palette::good()));
    } else {
        spans.push(badge(&t!("untrusted_allowed"), palette::bad()));
    }
    let (pwr, pwr_col) = if daemon.on_battery {
        (t!("on_battery_tag"), palette::warn())
    } else {
        (t!("ac_power_tag"), palette::muted())
    };
    spans.push(badge(&pwr, pwr_col));
    if daemon.battery_level != BATTERY_INVALID && daemon.battery_level <= 100 {
        spans.push(Span::styled(
            format!(" {}%", daemon.battery_level),
            Style::new().fg(palette::muted()),
        ));
    }
    if daemon.percentage > 0 && daemon.percentage < 100 {
        spans.push(badge(&format!("{}%", daemon.percentage), palette::accent()));
    }
    Line::from(spans)
}

fn pad(text: &str, width: usize) -> String {
    let mut out: String = text.chars().take(width).collect();
    out.extend(std::iter::repeat_n(
        ' ',
        width.saturating_sub(out.chars().count()),
    ));
    out
}

fn device_line(d: &FirmwareDevice) -> Line<'static> {
    let mut spans = vec![
        Span::styled(
            format!("   {}", pad(&d.display_name(), NAME_W)),
            Style::new().fg(palette::text()),
        ),
        Span::styled(pad(&d.version, VER_W), Style::new().fg(palette::muted())),
    ];
    if let Some(rel) = d.latest_upgrade() {
        spans.push(badge(&t!("update_to", ver = rel.version), palette::warn()));
    } else if d.is_updatable() {
        spans.push(badge(&t!("up_to_date"), palette::good()));
    }
    if d.needs_activation() {
        spans.push(badge(&t!("needs_activation"), palette::accent()));
    }
    if d.is_locked() {
        spans.push(badge(&t!("locked"), palette::warn()));
    }
    if d.needs_reboot() {
        spans.push(badge(&t!("needs_reboot"), palette::muted()));
    } else if d.needs_shutdown() {
        spans.push(badge(&t!("needs_shutdown"), palette::muted()));
    }
    if !d.update_error.is_empty() {
        spans.push(badge("!", palette::bad()));
    }
    Line::from(spans)
}

fn remote_line(r: &Remote) -> Line<'static> {
    let (st, col) = if r.enabled {
        (t!("remote_enabled"), palette::good())
    } else {
        (t!("remote_disabled"), palette::muted())
    };
    Line::from(vec![
        Span::styled(
            format!("   {}", pad(&r.id, 18)),
            Style::new().fg(palette::text()),
        ),
        Span::styled(pad(&r.title, 36), Style::new().fg(palette::muted())),
        badge(&st, col),
    ])
}

fn badge(text: &str, color: ratatui::style::Color) -> Span<'static> {
    Span::styled(format!(" [{text}]"), Style::new().fg(color))
}

pub(crate) fn trouble_text(trouble: &Trouble) -> String {
    match trouble {
        Trouble::NoService => t!("no_service").into_owned(),
        Trouble::Other(err) => t!("failed", error = clean(err)).into_owned(),
    }
}
