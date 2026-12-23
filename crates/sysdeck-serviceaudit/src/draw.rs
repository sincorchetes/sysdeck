//! Drawing the audit: the services by exposure, and what the one under the cursor leaves open.

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph},
};
use rust_i18n::t;
use sysdeck_core::security::{Report, Verdict};
use sysdeck_panel::palette;

use crate::{exceptions, panel::ServiceAuditPanel};

/// Rows the detail of the service under the cursor may take, borders included.
const DETAIL_ROWS: u16 = 12;

pub fn draw(panel: &mut ServiceAuditPanel, frame: &mut Frame, area: Rect) {
    let [head, list, detail, keys] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(4),
        Constraint::Length(DETAIL_ROWS),
        Constraint::Length(1),
    ])
    .areas(area);
    frame.render_widget(Paragraph::new(muted(&t!("audit_keys"))), keys);
    let audit = match &panel.result {
        None => return frame.render_widget(Paragraph::new(muted(&t!("audit_reading"))), list),
        Some(Err(reason)) => {
            let text = t!("audit_unreadable", error = clean(reason));
            return frame.render_widget(Paragraph::new(muted(&text)), list);
        }
        Some(Ok(audit)) => audit,
    };
    let title = t!(if panel.user {
        "audit_title_user"
    } else {
        "audit_title"
    });
    let block = framed(title.into_owned());
    let inner = block.inner(list);
    frame.render_widget(block, list);
    let name = t!(format!("mac_{}", audit.mac.name()));
    frame.render_widget(Paragraph::new(muted(&t!("audit_mac", name = name))), head);
    if audit.reports.is_empty() {
        return frame.render_widget(Paragraph::new(muted(&t!("audit_empty"))), inner);
    }
    let cursor = panel.cursor;
    let lines = audit
        .reports
        .iter()
        .enumerate()
        .map(|(at, report)| row(report, at == cursor))
        .collect();
    panel.scroll.reveal(cursor, usize::from(inner.height));
    panel.scroll.show_list(frame, inner, lines, cursor);
    if let Some(report) = panel.selected() {
        draw_detail(frame, detail, report);
    }
}

fn framed(title: String) -> Block<'static> {
    Block::default()
        .borders(Borders::ALL)
        .border_style(Style::new().fg(palette::muted()))
        .title(Span::styled(
            format!(" {title} "),
            Style::new()
                .fg(palette::accent())
                .add_modifier(Modifier::BOLD),
        ))
}

fn muted(text: &str) -> Line<'static> {
    Line::styled(format!(" {text}"), Style::new().fg(palette::muted()))
}

/// Text that came from outside, with nothing in it that could act on the terminal.
fn clean(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
}

fn row(report: &Report, selected: bool) -> Line<'static> {
    let verdict = report.verdict();
    let base = if selected {
        Style::new().add_modifier(Modifier::REVERSED)
    } else {
        Style::new()
    };
    Line::from(vec![
        Span::styled(format!(" {:>4}  ", report.score()), base.fg(color(verdict))),
        Span::styled(
            format!("{:<9}", t!(format!("verdict_{}", verdict.name()))),
            base.fg(color(verdict)),
        ),
        Span::styled(clean(&report.unit), base.fg(palette::text())),
    ])
}

fn color(verdict: Verdict) -> Color {
    match verdict {
        Verdict::Unsafe | Verdict::Exposed => palette::bad(),
        Verdict::Medium => palette::warn(),
        Verdict::Ok | Verdict::Safe => palette::good(),
    }
}

fn draw_detail(frame: &mut Frame, area: Rect, report: &Report) {
    let block = framed(t!("audit_detail", unit = clean(&report.unit)).into_owned());
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let mut lines = vec![muted(&t!(
        "audit_known",
        count = report.known,
        open = report.open.len()
    ))];
    // Known and accepted: said, with its score as it is.
    if let Some(key) = exceptions::why(&report.unit) {
        lines.push(Line::styled(
            format!(" {}", t!(key)),
            Style::new().fg(palette::accent()),
        ));
    }
    if report.open.is_empty() {
        lines.push(muted(&t!("audit_nothing_open")));
    }
    lines.extend(report.open.iter().map(|finding| {
        Line::from(vec![
            Span::styled(
                format!(" {}", finding.name),
                Style::new().fg(palette::text()),
            ),
            Span::styled(
                format!(" [{}]", finding.weight),
                Style::new().fg(palette::muted()),
            ),
        ])
    }));
    frame.render_widget(Paragraph::new(lines), inner);
}
