//! Drawing the panel: the machines of the session connection, and under them the detail of the
//! chosen one when it is open. When libvirt cannot be read there is one message and no table.

use crate::{panel::MachinesPanel, text::clean};
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Modifier, Style},
    text::Line,
    widgets::Paragraph,
};
use rust_i18n::t;
use sysdeck_libvirt::{HvError, Unavailable};
use sysdeck_panel::palette;

mod detail;
mod list;

/// The most rows the list takes while the detail is open; the rest scroll.
const MOST_LIST_ROWS_WITH_DETAIL: u16 = 10;

pub fn draw(panel: &mut MachinesPanel, frame: &mut Frame, area: Rect) {
    if let Some(words) = message(panel) {
        frame.render_widget(Paragraph::new(muted(&words)), area);
        return;
    }
    let [head, rest] = Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(area);
    frame.render_widget(Paragraph::new(title()), head);
    if panel.open.is_none() {
        list::draw(panel, frame, rest);
        return;
    }
    let rows = u16::try_from(panel.list().len()).unwrap_or(u16::MAX);
    let [table, detail_area] = Layout::vertical([
        Constraint::Length(rows.clamp(1, MOST_LIST_ROWS_WITH_DETAIL)),
        Constraint::Min(0),
    ])
    .areas(rest);
    list::draw(panel, frame, table);
    detail::draw(panel, frame, detail_area);
}

/// The one thing to say instead of the table, if the table cannot be shown.
fn message(panel: &MachinesPanel) -> Option<String> {
    match &panel.machines {
        None => Some(t!("reading").into_owned()),
        Some(Ok(_)) => None,
        Some(Err(error)) => Some(problem(error)),
    }
}

/// What a failed read says to the user; the text libvirt gave is sanitized and cut again.
pub fn problem(error: &HvError) -> String {
    match error {
        HvError::Unavailable(Unavailable::NotInstalled) => t!("view_not_installed").into_owned(),
        HvError::Unavailable(Unavailable::NotRunning) => t!("view_not_running").into_owned(),
        HvError::Denied => t!("view_denied").into_owned(),
        HvError::Failed(text) => t!("view_failed", text = clean(text.as_str(), 200)).into_owned(),
        HvError::NotFound => t!("view_gone").into_owned(),
        _ => t!("view_unavailable").into_owned(),
    }
}

fn muted(text: &str) -> Line<'static> {
    Line::styled(format!(" {text}"), Style::new().fg(palette::muted()))
}

fn title() -> Line<'static> {
    Line::styled(
        format!(" {}", t!("machines_title")),
        Style::new()
            .fg(palette::accent())
            .add_modifier(Modifier::BOLD),
    )
}

#[cfg(test)]
mod tests;
