//! Drawing the audit log: the newest requests first, and the whole line of the one under the cursor.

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
    journal::{Record, Trouble},
    panel::AuditLogPanel,
};

/// Rows the detail of the record under the cursor may take, borders included.
const DETAIL_ROWS: u16 = 6;

pub fn draw(panel: &mut AuditLogPanel, frame: &mut Frame, area: Rect) {
    let [list, detail, keys] = Layout::vertical([
        Constraint::Min(4),
        Constraint::Length(DETAIL_ROWS),
        Constraint::Length(1),
    ])
    .areas(area);
    frame.render_widget(Paragraph::new(muted(&t!("keys"))), keys);
    match &panel.result {
        None => return frame.render_widget(Paragraph::new(muted(&t!("reading"))), list),
        Some(Err(Trouble::Unreadable)) => {
            return frame.render_widget(Paragraph::new(muted(&t!("unreadable"))), list);
        }
        Some(Err(Trouble::Other(reason))) => {
            let text = t!("failed", error = reason);
            return frame.render_widget(Paragraph::new(muted(&text)), list);
        }
        Some(Ok(records)) if records.is_empty() => {
            return frame.render_widget(Paragraph::new(muted(&t!("empty"))), list);
        }
        Some(Ok(_)) => {}
    }
    let block = framed(t!("list_title").into_owned());
    let inner = block.inner(list);
    frame.render_widget(block, list);
    let cursor = panel.cursor;
    let lines = panel
        .records()
        .iter()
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
    let outcome = if record.refused {
        (t!("refused"), palette::bad())
    } else {
        (t!("done"), palette::good())
    };
    Line::from(vec![
        Span::styled(
            format!(" {}  ", utc_text(record.time)),
            base.fg(palette::muted()),
        ),
        Span::styled(format!("{:<9}", outcome.0), base.fg(outcome.1)),
        Span::styled(format!("{:<20}", record.unit), base.fg(palette::accent())),
        Span::styled(record.message.clone(), base.fg(palette::text())),
    ])
}

fn draw_detail(frame: &mut Frame, area: Rect, record: &Record) {
    let block = framed(t!("detail", unit = record.unit).into_owned());
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let text = Paragraph::new(record.message.clone())
        .style(Style::new().fg(palette::text()))
        .wrap(Wrap { trim: true });
    frame.render_widget(text, inner);
}
