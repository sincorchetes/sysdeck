//! A row for each volume, and under the rows the whole story of the one that the cursor is on.

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
};
use rust_i18n::t;
use sysdeck_panel::{Load, palette};

use super::{
    Outcome, StatusPanel,
    report::{Calendar, Next, Report, Row, Standing},
};
use crate::text::{clean, failure, fit, when};

const NAME_WIDTH: usize = 26;
/// The longest name of a source (a dataset, 255 characters, with `zfs:`; a subvolume has 243 with
/// `btrfs:`): the question shows it whole.
const MOST_NAME: usize = 260;
const STATE_WIDTH: usize = 12;
const LATE_WIDTH: usize = 10;
const GOOD_WIDTH: usize = 14;
/// Rows of the foot: two lines, and while a question or its answer is there, room for a name of 260
/// characters to wrap on a narrow screen and still be whole.
const FOOT_ROWS: u16 = 2;
const FOOT_ROWS_WITH_NAME: u16 = 6;

pub fn draw(panel: &mut StatusPanel, frame: &mut Frame, area: Rect) {
    let [head, table, detail, foot] = Layout::vertical([
        Constraint::Length(1),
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
    if report.rows.is_empty() {
        say(frame, table, &t!("status_no_volumes"));
    } else {
        rows(panel, &report, frame, table);
        let chosen = report.rows.get(panel.cursor);
        let read = panel.read_at.unwrap_or(0);
        frame.render_widget(Paragraph::new(story(chosen, read)), detail);
    }
    let mut lines = said(panel);
    lines.extend(warnings(&report));
    lines.truncate(2);
    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), foot);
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

fn rows(panel: &mut StatusPanel, report: &Report, frame: &mut Frame, area: Rect) {
    let read = panel.read_at.unwrap_or(0);
    let mut lines = vec![columns()];
    lines.extend(report.rows.iter().enumerate().map(|(n, row)| {
        let line = row_line(row, read);
        if n == panel.cursor {
            line.style(
                Style::new()
                    .bg(palette::surface())
                    .add_modifier(Modifier::BOLD),
            )
        } else {
            line
        }
    }));
    panel
        .scroll
        .reveal(panel.cursor + 1, usize::from(area.height));
    panel.scroll.show(frame, area, lines);
}

fn columns() -> Line<'static> {
    Line::styled(
        format!(
            " {}{}{}{}{}",
            fit(&t!("col_volume"), NAME_WIDTH),
            fit(&t!("col_state"), STATE_WIDTH),
            fit(&t!("col_late"), LATE_WIDTH),
            fit(&t!("col_good"), GOOD_WIDTH),
            t!("col_next")
        ),
        Style::new().fg(palette::muted()),
    )
}

fn row_line(row: &Row, read: u64) -> Line<'static> {
    let Some(calendar) = &row.calendar else {
        return Line::from(vec![
            Span::raw(" "),
            Span::styled(fit(&row.name, NAME_WIDTH), Style::new().fg(palette::text())),
            Span::styled(
                t!("state_not_said").into_owned(),
                Style::new().fg(palette::muted()),
            ),
        ]);
    };
    let (word, color) = standing(calendar.standing);
    let late = calendar.late.map_or_else(|| "-".to_owned(), span);
    let late_color = if calendar.late.is_some() {
        palette::warn()
    } else {
        palette::muted()
    };
    Line::from(vec![
        Span::raw(" "),
        Span::styled(fit(&row.name, NAME_WIDTH), Style::new().fg(palette::text())),
        Span::styled(fit(&word, STATE_WIDTH), Style::new().fg(color)),
        Span::styled(fit(&late, LATE_WIDTH), Style::new().fg(late_color)),
        Span::styled(
            fit(&ago_short(calendar.ok, read), GOOD_WIDTH),
            Style::new().fg(palette::text()),
        ),
        Span::styled(next(calendar), Style::new().fg(palette::muted())),
    ])
}

fn standing(standing: Standing) -> (String, Color) {
    let color = match standing {
        Standing::Current => palette::good(),
        Standing::New | Standing::Busy => palette::muted(),
        Standing::Offline => palette::warn(),
        Standing::Failing | Standing::PinError | Standing::Unreadable | Standing::Unknown => {
            palette::bad()
        }
    };
    let key = format!("state_{}", standing.key());
    (t!(key.as_str()).into_owned(), color)
}

fn next(calendar: &Calendar) -> String {
    match calendar.next {
        Some(Next::Now) => t!("next_now").into_owned(),
        Some(Next::In(seconds)) => t!("next_in", span = span(seconds)).into_owned(),
        None => "-".into(),
    }
}

/// How long, in the biggest unit that fits: `45 s`, `12 min`, `3 h`, `2 d`.
pub fn span(seconds: u64) -> String {
    match seconds {
        0..=59 => t!("span_seconds", n = seconds),
        60..=3599 => t!("span_minutes", n = seconds / 60),
        3600..=86_399 => t!("span_hours", n = seconds / 3600),
        _ => t!("span_days", n = seconds / 86_400),
    }
    .into_owned()
}

/// A time as it was when it was read: `-` if there is none, `3 h ago`, or that it is in the future.
fn ago_short(time: Option<u64>, read: u64) -> String {
    match time {
        None => "-".into(),
        Some(time) if time > read => t!("in_the_future").into_owned(),
        Some(time) => t!("ago", span = span(read - time)).into_owned(),
    }
}

/// A time with its age and the moment it was, for the one that the cursor is on.
fn moment(time: Option<u64>, read: u64) -> String {
    match time {
        None => t!("never").into_owned(),
        Some(at) => format!(
            "{} ({})",
            ago_short(Some(at), read),
            when(i64::try_from(at).unwrap_or(0))
        ),
    }
}

fn story(chosen: Option<&Row>, read: u64) -> Vec<Line<'static>> {
    let Some(row) = chosen else {
        return vec![];
    };
    let name = clean(&row.name, 80);
    let Some(calendar) = &row.calendar else {
        return vec![Line::styled(
            format!(" {name}: {}", t!("story_not_said")),
            Style::new().fg(palette::muted()),
        )];
    };
    let (_, color) = standing(calendar.standing);
    let hint_key = format!("hint_{}", calendar.standing.key());
    let mut lines = vec![Line::styled(
        format!(" {name}: {}", t!(hint_key.as_str())),
        Style::new().fg(color),
    )];
    if calendar.standing == Standing::Unreadable {
        return lines;
    }
    let plain = Style::new().fg(palette::text());
    lines.push(Line::styled(
        format!(" {}", t!("story_good", when = moment(calendar.ok, read))),
        plain,
    ));
    lines.push(Line::styled(
        format!(
            " {}  {}",
            t!("story_last", when = moment(calendar.last, read)),
            t!("story_failed", when = moment(calendar.failed, read))
        ),
        plain,
    ));
    let late = calendar.late.map_or_else(
        || t!("story_not_late").into_owned(),
        |seconds| t!("story_late", span = span(seconds)).into_owned(),
    );
    lines.push(Line::styled(
        format!(" {late}  {}", next(calendar)),
        Style::new().fg(if calendar.late.is_some() {
            palette::warn()
        } else {
            palette::text()
        }),
    ));
    lines
}

/// What the lists leave out or did not make sense of, and the runs that a crash left.
fn warnings(report: &Report) -> Vec<Line<'static>> {
    let warn = Style::new().fg(palette::warn());
    let mut lines = Vec::new();
    if report.profile_unavailable {
        lines.push(Line::styled(
            format!(" {}", t!("warn_profile")),
            Style::new().fg(palette::bad()),
        ));
    }
    if report.truncated {
        lines.push(Line::styled(
            format!(" {}", t!("warn_truncated", n = super::report::MOST_LINES)),
            warn,
        ));
    }
    if report.ignored > 0 {
        lines.push(Line::styled(
            format!(" {}", t!("warn_ignored", n = report.ignored)),
            warn,
        ));
    }
    let runs = report.runs;
    if runs.alive + runs.left + runs.unknown > 0 {
        lines.push(Line::styled(
            format!(
                " {}",
                t!(
                    "runs",
                    alive = runs.alive,
                    left = runs.left,
                    unknown = runs.unknown
                )
            ),
            Style::new().fg(palette::muted()),
        ));
    }
    lines.truncate(2);
    lines
}
