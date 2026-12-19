//! Drawing the panel: the machines of the session connection, and under them the detail of the
//! chosen one when it is open. When libvirt cannot be read there is one message and no table.

use crate::{notice::Level, panel::MachinesPanel, text::clean};
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Modifier, Style},
    text::Line,
    widgets::Paragraph,
};
use rust_i18n::t;
use sysdeck_libvirt::{HvError, Unavailable};
use sysdeck_machine_spec::Connection;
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
    let [head, rest, foot] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(0),
        Constraint::Length(1),
    ])
    .areas(area);
    frame.render_widget(Paragraph::new(title(panel.hypervisor.connection())), head);
    frame.render_widget(Paragraph::new(footer(panel)), foot);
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
        Some(Err(error)) => Some(problem(error, panel.hypervisor.connection())),
    }
}

/// What a failed read says to the user; the text libvirt gave is sanitized and cut again.
pub fn problem(error: &HvError, connection: Connection) -> String {
    match error {
        HvError::Unavailable(Unavailable::NotInstalled) => match connection {
            Connection::Session => t!("view_not_installed"),
            Connection::System => t!("view_not_installed_system"),
        }
        .into_owned(),
        HvError::Unavailable(Unavailable::NotRunning) => t!("view_not_running").into_owned(),
        HvError::TimedOut => t!("view_timed_out").into_owned(),
        HvError::Denied => match connection {
            Connection::Session => t!("view_denied"),
            Connection::System => t!("view_denied_system"),
        }
        .into_owned(),
        HvError::Failed(text) => t!("view_failed", text = clean(text.as_str(), 200)).into_owned(),
        HvError::NotFound => t!("view_gone").into_owned(),
        HvError::Unsupported(_) => t!("view_unsupported").into_owned(),
        _ => t!("view_unavailable").into_owned(),
    }
}

/// The question a force off waits for, or how the last action ended.
fn footer(panel: &MachinesPanel) -> Line<'static> {
    if let Some(confirm) = &panel.confirm {
        let words = t!("confirm_force_off", name = clean(&confirm.name, 60));
        return Line::styled(format!(" {words}"), Style::new().fg(palette::warn()));
    }
    let Some(notice) = &panel.notice else {
        return Line::raw("");
    };
    let color = match notice.level {
        Level::Good => palette::good(),
        Level::Warn => palette::warn(),
        Level::Bad => palette::bad(),
    };
    Line::styled(
        format!(" {}", clean(&notice.text, 200)),
        Style::new().fg(color),
    )
}

fn muted(text: &str) -> Line<'static> {
    Line::styled(format!(" {text}"), Style::new().fg(palette::muted()))
}

fn title(connection: Connection) -> Line<'static> {
    let words = match connection {
        Connection::Session => t!("machines_title_session"),
        Connection::System => t!("machines_title_system"),
    };
    Line::styled(
        format!(" {words}"),
        Style::new()
            .fg(palette::accent())
            .add_modifier(Modifier::BOLD),
    )
}

#[cfg(test)]
mod tests;
