//! Drawing the access control: what is known about it, the newest refusals, and the whole line
//! of the one under the cursor.

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph, Wrap},
};
use rust_i18n::t;
use sysdeck_core::{
    security::mac::{Mac, Status},
    system_settings::utc_text,
};
use sysdeck_panel::{ask_box, palette};

use crate::{
    booleans_draw,
    event::{Event, Kind},
    journal::Trouble,
    panel::{AccessControlPanel, Pending, Seen, View},
};

/// Rows the detail of the event under the cursor may take, borders included.
const DETAIL_ROWS: u16 = 6;

pub fn draw(panel: &mut AccessControlPanel, frame: &mut Frame, area: Rect) {
    let Some(seen) = &panel.seen else {
        return frame.render_widget(Paragraph::new(muted(&t!("reading"))), area);
    };
    let lines = status_lines(&seen.status);
    let head_rows = u16::try_from(lines.len())
        .unwrap_or(u16::MAX)
        .saturating_add(2);
    let [head, list, detail, keys] = Layout::vertical([
        Constraint::Length(head_rows),
        Constraint::Min(4),
        Constraint::Length(DETAIL_ROWS),
        Constraint::Length(1),
    ])
    .areas(area);
    frame.render_widget(Paragraph::new(footer(panel, &seen.status)), keys);
    let block = framed(t!("status_title").into_owned());
    let inner = block.inner(head);
    frame.render_widget(block, head);
    frame.render_widget(Paragraph::new(lines), inner);
    match panel.view {
        View::Refusals => draw_events(panel, frame, list, detail),
        View::Booleans => booleans_draw::draw(panel, frame, list, detail),
    }
    if let Some(form) = &panel.booleans.form {
        form.draw(frame, area);
    }
    if let Some(pending) = &panel.pending {
        ask_box(frame, area, 64, &[question(pending)]);
    }
}

fn status_lines(status: &Status) -> Vec<Line<'static>> {
    let name = t!(format!("mac_{}", status.mac.name()));
    let mut lines = vec![Line::styled(
        format!(" {name}"),
        Style::new().fg(palette::accent()),
    )];
    if !status.modules.is_empty() {
        lines.push(muted(&t!("modules", list = status.modules)));
    }
    for (id, value) in &status.facts {
        let label = t!(format!("fact_{id}"));
        lines.push(muted(&format!("{label}: {value}")));
    }
    if status.mac == Mac::AppArmor {
        lines.push(muted(&t!("note_apparmor")));
    }
    lines
}

fn draw_events(panel: &mut AccessControlPanel, frame: &mut Frame, list: Rect, detail: Rect) {
    let Some(Seen { status, events, .. }) = &panel.seen else {
        return;
    };
    let text = match events {
        _ if status.mac == Mac::None => Some(t!("none_to_watch")),
        Err(Trouble::Unreadable) => Some(t!("unreadable")),
        Err(Trouble::Other(reason)) => Some(t!("failed", error = reason)),
        Ok(events) if events.is_empty() => Some(t!("empty")),
        Ok(_) => None,
    };
    if let Some(text) = text {
        return frame.render_widget(Paragraph::new(muted(&text)), list);
    }
    let block = framed(t!("list_title").into_owned());
    let inner = block.inner(list);
    frame.render_widget(block, list);
    let cursor = panel.cursor;
    let lines = panel
        .events()
        .iter()
        .enumerate()
        .map(|(at, event)| row(event, at == cursor))
        .collect();
    panel.scroll.reveal(cursor, usize::from(inner.height));
    panel.scroll.show_list(frame, inner, lines, cursor);
    if let Some(event) = panel.selected() {
        draw_detail(frame, detail, event);
    }
}

pub(crate) fn framed(title: String) -> Block<'static> {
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

pub(crate) fn muted(text: &str) -> Line<'static> {
    Line::styled(format!(" {text}"), Style::new().fg(palette::muted()))
}

fn row(event: &Event, selected: bool) -> Line<'static> {
    let base = if selected {
        Style::new().add_modifier(Modifier::REVERSED)
    } else {
        Style::new()
    };
    let (word, color) = match event.kind {
        Kind::Denied => (t!("denied"), palette::bad()),
        Kind::Logged => (t!("logged"), palette::warn()),
    };
    Line::from(vec![
        Span::styled(
            format!(" {}  ", utc_text(event.time)),
            base.fg(palette::muted()),
        ),
        Span::styled(format!("{word:<8}"), base.fg(color)),
        Span::styled(format!("{:<16}", event.comm), base.fg(palette::accent())),
        Span::styled(
            format!("{} {} ({})", event.action, event.object, event.subject),
            base.fg(palette::text()),
        ),
    ])
}

fn draw_detail(frame: &mut Frame, area: Rect, event: &Event) {
    let block = framed(t!("detail").into_owned());
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let text = Paragraph::new(event.message.clone())
        .style(Style::new().fg(palette::text()))
        .wrap(Wrap { trim: true });
    frame.render_widget(text, inner);
}

/// The line of keys, or what the last change said. `m` is offered only where SELinux runs.
fn footer(panel: &AccessControlPanel, status: &Status) -> Line<'static> {
    if let Some((text, good)) = &panel.notice {
        let color = if *good {
            palette::good()
        } else {
            palette::bad()
        };
        return Line::styled(format!(" {text}"), Style::new().fg(color));
    }
    let keys = match (status.mac, panel.view) {
        (Mac::SeLinux { .. }, View::Booleans) => t!("keys_booleans"),
        (Mac::SeLinux { .. }, View::Refusals) => t!("keys_selinux"),
        _ => t!("keys"),
    };
    muted(&keys)
}

/// What the box that waits for a yes asks.
fn question(pending: &Pending) -> String {
    match pending {
        Pending::Mode {
            enforcing: true, ..
        } => t!("ask_enforcing").into_owned(),
        Pending::Mode {
            enforcing: false, ..
        } => t!("ask_permissive").into_owned(),
        Pending::Boolean {
            name, value: true, ..
        } => t!("ask_boolean_on", name = name).into_owned(),
        Pending::Boolean { name, .. } => t!("ask_boolean_off", name = name).into_owned(),
    }
}
