//! The table of the volumes: its columns and a row for each.

use ratatui::{
    Frame,
    layout::Rect,
    style::{Color, Modifier, Style},
    text::{Line, Span},
};
use rust_i18n::t;
use sysdeck_panel::palette;

use super::clock::{ago_short, span};
use crate::{
    status::{
        StatusPanel,
        report::{Calendar, Next, Report, Row, Standing},
    },
    text::fit,
};

const NAME_WIDTH: usize = 26;
const STATE_WIDTH: usize = 12;
const LATE_WIDTH: usize = 10;
const GOOD_WIDTH: usize = 14;

pub(super) fn rows(panel: &mut StatusPanel, report: &Report, frame: &mut Frame, area: Rect) {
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

pub(super) fn standing(standing: Standing) -> (String, Color) {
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

pub(super) fn next(calendar: &Calendar) -> String {
    match calendar.next {
        Some(Next::Now) => t!("next_now").into_owned(),
        Some(Next::In(seconds)) => t!("next_in", span = span(seconds)).into_owned(),
        None => "-".into(),
    }
}
