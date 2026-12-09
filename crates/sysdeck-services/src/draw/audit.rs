//! Drawing the security audit: the services by exposure, and what the one under the cursor
//! leaves open.

use ratatui::style::Color;
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
};
use rust_i18n::t;
use sysdeck_core::security::{Report, Verdict};
use sysdeck_panel::palette;

use super::{clean, framed, muted};
use crate::panel::ServicesPanel;

/// Rows the detail of the service under the cursor may take, borders included.
const DETAIL_ROWS: u16 = 12;

pub fn draw(panel: &mut ServicesPanel, frame: &mut Frame, area: Rect) {
    let view = &mut panel.audit;
    let [head, list, detail, keys] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(4),
        Constraint::Length(DETAIL_ROWS),
        Constraint::Length(1),
    ])
    .areas(area);
    frame.render_widget(Paragraph::new(muted(&t!("audit_keys"))), keys);
    let audit = match &view.result {
        None => return frame.render_widget(Paragraph::new(muted(&t!("audit_reading"))), list),
        Some(Err(reason)) => {
            let text = t!("audit_unreadable", error = clean(reason));
            return frame.render_widget(Paragraph::new(muted(&text)), list);
        }
        Some(Ok(audit)) => audit,
    };
    let title = t!(if view.user {
        "audit_title_user"
    } else {
        "audit_title"
    });
    let block = framed(Some(title.into_owned()));
    let inner = block.inner(list);
    frame.render_widget(block, list);
    let name = t!(format!("mac_{}", audit.mac.name()));
    frame.render_widget(Paragraph::new(muted(&t!("audit_mac", name = name))), head);
    if audit.reports.is_empty() {
        return frame.render_widget(Paragraph::new(muted(&t!("audit_empty"))), inner);
    }
    let lines = audit
        .reports
        .iter()
        .enumerate()
        .map(|(at, report)| row(report, at == view.cursor))
        .collect();
    view.scroll.reveal(view.cursor, usize::from(inner.height));
    view.scroll.show_list(frame, inner, lines, view.cursor);
    if let Some(report) = view.selected() {
        draw_detail(frame, detail, report);
    }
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
    let block = framed(Some(
        t!("audit_detail", unit = clean(&report.unit)).into_owned(),
    ));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let mut lines = vec![muted(&t!(
        "audit_known",
        count = report.known,
        open = report.open.len()
    ))];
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
