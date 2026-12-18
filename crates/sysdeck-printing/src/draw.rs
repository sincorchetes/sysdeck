//! Drawing the panel: the printers, the queue of the user and a line for the last action. When
//! CUPS cannot be read there is one message and no table.

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Modifier, Style},
    text::Line,
    widgets::Paragraph,
};
use rust_i18n::t;
use sysdeck_panel::palette;

use crate::{
    backend::Failure,
    panel::{PrintingPanel, Section},
};

mod dialog;
mod found;
mod jobs;
mod printers;

/// The most rows the printers take; the rest scroll.
const MOST_PRINTER_ROWS: usize = 8;

pub fn draw(panel: &mut PrintingPanel, frame: &mut Frame, area: Rect) {
    let rows = panel.printer_list().len().clamp(1, MOST_PRINTER_ROWS);
    let found_rows = found::rows(panel);
    let [
        printers_head,
        printers_body,
        jobs_head,
        jobs_body,
        found_head,
        found_body,
        foot,
    ] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(u16::try_from(rows).unwrap_or(1)),
        Constraint::Length(1),
        Constraint::Min(0),
        Constraint::Length(u16::from(found_rows > 0)),
        Constraint::Length(found_rows.saturating_sub(1)),
        Constraint::Length(1),
    ])
    .areas(area);
    frame.render_widget(Paragraph::new(footer(panel)), foot);
    if let Some(form) = &panel.dialog {
        let height = area.height.saturating_sub(1);
        dialog::draw(form, frame, Rect { height, ..area });
        return;
    }
    if let Some(words) = message(panel) {
        frame.render_widget(Paragraph::new(muted(words)), printers_head);
        return;
    }
    frame.render_widget(
        Paragraph::new(title(panel, Section::Printers)),
        printers_head,
    );
    printers::draw(panel, frame, printers_body);
    frame.render_widget(Paragraph::new(title(panel, Section::Jobs)), jobs_head);
    jobs::draw(panel, frame, jobs_body);
    found::draw(panel, frame, found_head, found_body);
}

/// The one thing to say instead of the tables, if the tables cannot be shown.
fn message(panel: &PrintingPanel) -> Option<String> {
    let key = match panel.problem() {
        Some(Failure::NotRunning) => "view_not_running",
        Some(Failure::NotInstalled) => "view_not_installed",
        Some(Failure::NeedsAuthorization) => "view_needs_authorization",
        Some(Failure::ServiceMissing) => "view_service_missing",
        Some(Failure::Gone | Failure::HelperMissing | Failure::Other) => "view_unavailable",
        None if panel.printers.is_none() || panel.jobs.is_none() => "reading",
        None => return None,
    };
    Some(t!(key).into_owned())
}

fn muted(text: String) -> Line<'static> {
    Line::styled(format!(" {text}"), Style::new().fg(palette::muted()))
}

fn title(panel: &PrintingPanel, section: Section) -> Line<'static> {
    let text = match section {
        Section::Printers => t!("printers_title"),
        Section::Jobs => t!("jobs_title"),
        Section::Found => t!("found_title"),
    };
    let style = if panel.section == section {
        Style::new()
            .fg(palette::accent())
            .add_modifier(Modifier::BOLD)
    } else {
        Style::new().fg(palette::muted())
    };
    Line::styled(format!(" {text}"), style)
}

/// A row of a list: the chosen one of the section that has the keys is marked.
fn row(line: Line<'static>, chosen: bool) -> Line<'static> {
    if chosen {
        line.style(
            Style::new()
                .bg(palette::surface())
                .add_modifier(Modifier::BOLD),
        )
    } else {
        line
    }
}

fn footer(panel: &PrintingPanel) -> Line<'static> {
    if let Some(confirm) = &panel.confirm {
        let words = t!(
            "confirm_cancel",
            id = confirm.pin.id,
            name = crate::text::clean(&confirm.name, 80)
        );
        return Line::styled(format!(" {words}"), Style::new().fg(palette::warn()));
    }
    if let Some(printer) = panel.dialog.as_ref().and_then(|form| form.staged.as_ref()) {
        let driver = dialog::driver_name(&printer.driver);
        let words = t!(
            "confirm_add",
            name = printer.name,
            uri = crate::text::clean(printer.uri.as_str(), 120),
            driver = driver
        );
        return Line::styled(format!(" {words}"), Style::new().fg(palette::warn()));
    }
    if let Some(pin) = &panel.removal {
        let words = t!("confirm_remove", name = pin.name, queued = pin.queued);
        return Line::styled(format!(" {words}"), Style::new().fg(palette::warn()));
    }
    match &panel.notice {
        Some(notice) if notice.good => Line::styled(
            format!(" {}", notice.text),
            Style::new().fg(palette::good()),
        ),
        Some(notice) => Line::styled(format!(" {}", notice.text), Style::new().fg(palette::bad())),
        None => Line::raw(""),
    }
}

#[cfg(test)]
mod style_tests;
#[cfg(test)]
mod tests;
