//! The lines of the box, from the top: the same words as the rest of sysdeck.

use rust_i18n::t;
use sysdeck_core::printing_service::Group;
use sysdeck_overlay::Role;

use crate::{
    row::Row,
    window::{Answer, Phase, Said, Window},
};

/// Most lines of jobs drawn at once; the list moves with the one that is chosen.
pub const ROWS: usize = 12;

/// The reasons that have a translation; any other is shown as the service said it.
const KNOWN: [&str; 16] = [
    "media-empty",
    "media-needed",
    "media-jam",
    "toner-empty",
    "marker-supply-empty",
    "offline",
    "shutdown",
    "connecting-to-device",
    "cover-open",
    "door-open",
    "input-tray-missing",
    "output-area-full",
    "job-canceled-at-device",
    "job-aborted-by-system",
    "printer-stopped",
    "document-format-error",
];

pub(crate) fn words(window: &Window) -> Vec<(String, Role)> {
    let mut lines = vec![(t!("title").into_owned(), Role::Title)];
    let problem = match window.phase {
        Phase::Missing => Some("view_missing"),
        Phase::CupsDown => Some("view_cups_down"),
        _ => None,
    };
    if let Some(problem) = problem {
        lines.push((t!(problem).into_owned(), Role::Wrong));
        lines.push((String::new(), Role::Gap));
        lines.push((t!("help_closed").into_owned(), Role::Quiet));
        return lines;
    }
    lines.extend(rows(window));
    lines.push((String::new(), Role::Gap));
    if let Some(said) = window.said {
        lines.push(said_line(said));
    }
    lines.push((t!("help").into_owned(), Role::Quiet));
    lines
}

fn said_line(said: Said) -> (String, Role) {
    let (key, role) = match said {
        Said::Answered(Answer::Done(action)) => (format!("said.done.{action:?}"), Role::What),
        Said::Answered(Answer::Changed) => ("said.changed".to_owned(), Role::Wrong),
        Said::Answered(Answer::Missing) => ("said.missing".to_owned(), Role::Wrong),
        Said::Answered(Answer::Failed) => ("said.failed".to_owned(), Role::Wrong),
        Said::NotForThis => ("said.not_for_this".to_owned(), Role::Wrong),
    };
    (t!(key.to_lowercase()).into_owned(), role)
}

/// The jobs under the title of their group, as many lines as fit around the chosen one.
fn rows(window: &Window) -> Vec<(String, Role)> {
    if window.rows.is_empty() {
        return vec![(t!("no_jobs").into_owned(), Role::Quiet)];
    }
    let now = (window.now)();
    let mut lines = Vec::new();
    let mut chosen_line = 0;
    let mut group = None;
    for (place, row) in window.rows.iter().enumerate() {
        if group != Some(row.group) {
            group = Some(row.group);
            let count = window.rows.iter().filter(|r| r.group == row.group).count();
            let name = t!(group_key(row.group)).into_owned();
            lines.push((format!("{name} ({count})"), Role::Quiet));
        }
        if place == window.selected {
            chosen_line = lines.len();
        }
        lines.push(line(row, place == window.selected, now));
    }
    let first = (chosen_line + 1).saturating_sub(ROWS);
    lines.into_iter().skip(first).take(ROWS).collect()
}

fn group_key(group: Group) -> &'static str {
    match group {
        Group::Queued => "group.queued",
        Group::Printing => "group.printing",
        Group::Completed => "group.completed",
        Group::Error => "group.error",
    }
}

fn line(row: &Row, chosen: bool, now: u64) -> (String, Role) {
    let mark = if chosen { '>' } else { ' ' };
    let mut text = format!("{mark} {} · {}", row.printer, row.title);
    let age = age(now, row.created);
    if !age.is_empty() {
        text.push_str(&format!(" · {age}"));
    }
    if row.group == Group::Error && !row.reason.is_empty() {
        text.push_str(&format!(" · {}", reason(&row.reason)));
    }
    let role = match (chosen, row.group) {
        (true, _) => Role::What,
        (false, Group::Error) => Role::Wrong,
        (false, _) => Role::Quiet,
    };
    (text, role)
}

fn reason(keyword: &str) -> String {
    if KNOWN.contains(&keyword) {
        t!(format!("reason.{keyword}")).into_owned()
    } else {
        keyword.to_owned()
    }
}

/// How long ago, in the largest unit that fits; nothing for a job with no time.
pub(crate) fn age(now: u64, then: u64) -> String {
    if then == 0 {
        return String::new();
    }
    let seconds = now.saturating_sub(then);
    match seconds {
        0..60 => t!("age.now").into_owned(),
        60..3600 => t!("age.minutes", count = seconds / 60).into_owned(),
        3600..86_400 => t!("age.hours", count = seconds / 3600).into_owned(),
        _ => t!("age.days", count = seconds / 86_400).into_owned(),
    }
}

#[cfg(test)]
mod tests;
