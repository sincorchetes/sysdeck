//! The whole story of the volume under the cursor, and what the lists leave out.

use ratatui::{style::Style, text::Line};
use rust_i18n::t;
use sysdeck_panel::palette;

use super::{
    clock::{moment, span},
    rows::{next, standing},
};
use crate::{
    status::report::{Report, Row, Standing},
    text::clean,
};

pub(super) fn story(chosen: Option<&Row>, read: u64) -> Vec<Line<'static>> {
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
pub(super) fn warnings(report: &Report) -> Vec<Line<'static>> {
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
            format!(
                " {}",
                t!("warn_truncated", n = crate::status::report::MOST_LINES)
            ),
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
