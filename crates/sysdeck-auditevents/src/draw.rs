//! Drawing the audit events: the newest first, and the whole line of the one under the cursor.

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph, Wrap},
};
use rust_i18n::t;
use sysdeck_core::system_settings::utc_text;
use sysdeck_panel::palette;

use crate::{
    journal::Trouble,
    panel::AuditEventsPanel,
    record::{Outcome, Record},
};

/// Rows the detail of the record under the cursor may take, borders included.
const DETAIL_ROWS: u16 = 6;

pub fn draw(panel: &mut AuditEventsPanel, frame: &mut Frame, area: Rect) {
    let [list, detail, keys] = Layout::vertical([
        Constraint::Min(4),
        Constraint::Length(DETAIL_ROWS),
        Constraint::Length(1),
    ])
    .areas(area);
    frame.render_widget(Paragraph::new(muted(&t!("keys"))), keys);
    let text = match &panel.result {
        None => Some(t!("reading")),
        Some(Err(Trouble::Unreadable)) => Some(t!("unreadable")),
        Some(Err(Trouble::Other(reason))) => Some(t!("failed", error = reason)),
        Some(Ok(records)) if records.is_empty() => Some(t!("empty")),
        Some(Ok(_)) if panel.visible().is_empty() => Some(t!("no_failures")),
        Some(Ok(_)) => None,
    };
    if let Some(text) = text {
        return frame.render_widget(Paragraph::new(muted(&text)).wrap(Wrap { trim: true }), list);
    }
    let title = t!(if panel.failures_only {
        "list_title_failures"
    } else {
        "list_title"
    });
    let block = framed(title.into_owned());
    let inner = block.inner(list);
    frame.render_widget(block, list);
    let cursor = panel.cursor;
    let lines = panel
        .visible()
        .into_iter()
        .enumerate()
        .map(|(at, record)| row(record, at == cursor))
        .collect();
    panel.scroll.reveal(cursor, usize::from(inner.height));
    panel.scroll.show_list(frame, inner, lines, cursor);
    if let Some(record) = panel.selected() {
        draw_detail(frame, detail, record);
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

fn row(record: &Record, selected: bool) -> Line<'static> {
    let base = if selected {
        Style::new().add_modifier(Modifier::REVERSED)
    } else {
        Style::new()
    };
    let (word, color) = match record.outcome {
        Outcome::Success => (t!("success"), palette::good()),
        Outcome::Failed => (t!("failure"), palette::bad()),
        Outcome::Unsaid => (std::borrow::Cow::Borrowed("-"), palette::muted()),
    };
    Line::from(vec![
        Span::styled(
            format!(" {}  ", utc_text(record.time)),
            base.fg(palette::muted()),
        ),
        Span::styled(format!("{word:<8}"), base.fg(color)),
        Span::styled(format!("{:<18}", record.kind), base.fg(palette::accent())),
        Span::styled(format!("{:<12}", record.user), base.fg(palette::text())),
        Span::styled(record.what.clone(), base.fg(palette::text())),
    ])
}

fn draw_detail(frame: &mut Frame, area: Rect, record: &Record) {
    let block = framed(t!("detail").into_owned());
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let text = Paragraph::new(record.message.clone())
        .style(Style::new().fg(palette::text()))
        .wrap(Wrap { trim: true });
    frame.render_widget(text, inner);
}
