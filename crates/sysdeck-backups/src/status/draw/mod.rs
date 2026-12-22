//! A row for each volume, and under the rows the whole story of the one that the cursor is on.

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Modifier, Style},
    text::Line,
    widgets::{Paragraph, Wrap},
};
use rust_i18n::t;
use sysdeck_panel::{Load, palette};

use super::{Outcome, StatusPanel};
use crate::text::{clean, failure, when};

mod clock;
mod maintenance;
mod rows;
mod story;

#[cfg(test)]
pub use clock::span;

/// The longest name of a source (a dataset, 255 characters, with `zfs:`; a subvolume has 243 with
/// `btrfs:`): the question shows it whole.
const MOST_NAME: usize = 260;
/// Rows of the foot: two lines, and while a question or its answer is there, room for a name of 260
/// characters to wrap on a narrow screen and still be whole.
const FOOT_ROWS: u16 = 2;
const FOOT_ROWS_WITH_NAME: u16 = 6;
/// Rows of the maintenance: its state and the details of the last round.
const MAINTENANCE_ROWS: u16 = 2;

pub fn draw(panel: &mut StatusPanel, frame: &mut Frame, area: Rect) {
    let [head, maintenance, table, detail, foot] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(maintenance_rows(panel)),
        Constraint::Min(2),
        Constraint::Length(5),
        Constraint::Length(foot_rows(panel)),
    ])
    .areas(area);
    frame.render_widget(Paragraph::new(heading(panel)), head);
    let report = match &panel.report {
        Load::Idle | Load::Loading => return say(frame, table, &t!("status_reading")),
        Load::Failed(why) => {
            let words = t!("status_failed", why = failure(*why));
            return frame.render_widget(
                Paragraph::new(Line::styled(
                    format!(" {words}"),
                    Style::new().fg(palette::bad()),
                )),
                table,
            );
        }
        Load::Ready(report) => report.clone(),
    };
    let read = panel.read_at.unwrap_or(0);
    if let Some(said) = &report.maintenance {
        frame.render_widget(Paragraph::new(maintenance::lines(said, read)), maintenance);
    }
    if report.rows.is_empty() {
        say(frame, table, &t!("status_no_volumes"));
    } else {
        rows::rows(panel, &report, frame, table);
        let chosen = report.rows.get(panel.cursor);
        frame.render_widget(Paragraph::new(story::story(chosen, read)), detail);
    }
    let mut lines = said(panel);
    lines.extend(story::warnings(&report));
    lines.truncate(2);
    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), foot);
}

/// The maintenance takes two rows when the service said how it stands, and none when it did not (an older
/// service, or a list that could not be read).
fn maintenance_rows(panel: &StatusPanel) -> u16 {
    match &panel.report {
        Load::Ready(report) if report.maintenance.is_some() => MAINTENANCE_ROWS,
        _ => 0,
    }
}

/// The foot is tall while it says a name, so that a long one wraps and is not cut.
fn foot_rows(panel: &StatusPanel) -> u16 {
    if panel.ask.is_some() || panel.outcome.is_some() {
        FOOT_ROWS_WITH_NAME
    } else {
        FOOT_ROWS
    }
}

/// The question that waits, or what came of the copy that was asked for.
fn said(panel: &StatusPanel) -> Vec<Line<'static>> {
    if let Some(name) = &panel.ask {
        let name = clean(name, MOST_NAME);
        return vec![
            Line::styled(
                format!(" {}", t!("run_question", name = name)),
                Style::new()
                    .fg(palette::warn())
                    .add_modifier(Modifier::BOLD),
            ),
            Line::styled(
                format!(" {}", t!("run_answers")),
                Style::new().fg(palette::muted()),
            ),
        ];
    }
    match &panel.outcome {
        None => vec![],
        Some(Outcome::Started(name)) => vec![Line::styled(
            format!(" {}", t!("run_started", name = clean(name, MOST_NAME))),
            Style::new().fg(palette::good()),
        )],
        Some(Outcome::NotStarted(name, why)) => vec![Line::styled(
            format!(
                " {}",
                t!(
                    "run_not_started",
                    name = clean(name, MOST_NAME),
                    why = failure(*why)
                )
            ),
            Style::new().fg(palette::bad()),
        )],
    }
}

fn say(frame: &mut Frame, area: Rect, text: &str) {
    frame.render_widget(
        Paragraph::new(Line::styled(
            format!(" {text}"),
            Style::new().fg(palette::muted()),
        )),
        area,
    );
}

fn heading(panel: &StatusPanel) -> Line<'static> {
    let at = panel
        .read_at
        .map(|at| when(i64::try_from(at).unwrap_or(0)))
        .map(|time| t!("status_read_at", at = time).into_owned())
        .unwrap_or_default();
    Line::styled(
        format!(" {} {at}", t!("status_title")),
        Style::new()
            .fg(palette::accent())
            .add_modifier(Modifier::BOLD),
    )
}
