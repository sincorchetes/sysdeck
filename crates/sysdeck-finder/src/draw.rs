//! The Finder on the screen: the line being typed, what is said of the index or of the last thing done,
//! and the results.

use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
};
use rust_i18n::t;
use sysdeck_finder_index::{Kind, MAX_QUERY_BYTES, MAX_WORDS, QueryError};
use sysdeck_panel::palette;

use crate::age::{Age, age};
use crate::model::{IndexState, Row, Summary};
use crate::state::{Finder, Notice};

/// The lines above the list: the line typed, what is said, and a blank.
const HEADER: u16 = 3;

pub fn draw(frame: &mut Frame, area: Rect, finder: &mut Finder, now: u64) {
    let header = Rect {
        height: area.height.min(HEADER),
        ..area
    };
    let list = Rect {
        y: area.y.saturating_add(header.height),
        height: area.height.saturating_sub(header.height),
        ..area
    };
    let lines = vec![typed(finder), said(finder, now), Line::raw("")];
    frame.render_widget(Paragraph::new(lines), header);
    finder.offset = window(finder.selected, finder.offset, usize::from(list.height));
    frame.render_widget(Paragraph::new(results(finder, list.height)), list);
}

/// The first row to show so that the selected one is on the screen, moving as little as it can.
pub(crate) fn window(selected: usize, offset: usize, height: usize) -> usize {
    if height == 0 {
        return selected;
    }
    // The first row may be anywhere from the one that puts the selected one last to the selected one.
    offset.clamp((selected + 1).saturating_sub(height), selected)
}

fn muted(text: String) -> Line<'static> {
    Line::styled(text, Style::new().fg(palette::muted()))
}

/// Text that came from a file name, with what could write to the terminal taken out.
pub(crate) fn clean(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
}

fn typed(finder: &Finder) -> Line<'static> {
    Line::from(vec![
        Span::styled("> ", Style::new().fg(palette::accent())),
        Span::styled(clean(&finder.query), Style::new().fg(palette::text())),
        Span::styled(" ", Style::new().add_modifier(Modifier::REVERSED)),
    ])
}

/// What the last thing done said, or else what is wrong with the question, or else the state of the index.
fn said(finder: &Finder, now: u64) -> Line<'static> {
    if let Some(notice) = &finder.notice {
        return notice_line(notice);
    }
    if let Some(error) = &finder.query_error {
        return Line::styled(query_error(error), Style::new().fg(palette::bad()));
    }
    match &finder.index {
        IndexState::Ready(summary) => muted(summary_text(summary, finder.scanning, now)),
        _ => muted(String::new()),
    }
}

fn notice_line(notice: &Notice) -> Line<'static> {
    let (text, color) = match notice {
        Notice::Copied(path) => (t!("copied", path = clean(path)), palette::good()),
        Notice::Gone => (t!("gone"), palette::warn()),
        Notice::Changed => (t!("changed"), palette::warn()),
        Notice::ScanStarted => (t!("scan_started"), palette::good()),
        Notice::ScanFailed(error) => (t!("scan_failed", error = clean(error)), palette::bad()),
        Notice::IndexUpdated => (t!("index_updated"), palette::good()),
    };
    Line::styled(text.into_owned(), Style::new().fg(color))
}

fn query_error(error: &QueryError) -> String {
    match error {
        QueryError::Empty => String::new(),
        QueryError::TooLong => t!("q_too_long", limit = MAX_QUERY_BYTES).into_owned(),
        QueryError::TooManyWords => t!("q_too_many_words", limit = MAX_WORDS).into_owned(),
    }
}

fn age_text(summary: &Summary, now: u64) -> String {
    match age(summary.scanned_at, now) {
        Age::Now => t!("age_now").into_owned(),
        Age::Minutes(count) => t!("age_minutes", count = count).into_owned(),
        Age::Hours(count) => t!("age_hours", count = count).into_owned(),
        Age::Days(count) => t!("age_days", count = count).into_owned(),
    }
}

/// How many names, how long ago, and what is not whole about it.
fn summary_text(summary: &Summary, scanning: bool, now: u64) -> String {
    let mut parts = vec![
        t!(
            "ready",
            entries = summary.entries,
            age = age_text(summary, now)
        )
        .into_owned(),
    ];
    if summary.partial {
        parts.push(t!("partial").into_owned());
    }
    if summary.skipped > 0 {
        parts.push(t!("skipped", count = summary.skipped).into_owned());
    }
    if scanning {
        parts.push(t!("scanning").into_owned());
    }
    parts.join("  ·  ")
}

fn results(finder: &Finder, height: u16) -> Vec<Line<'static>> {
    if finder.rows.is_empty() {
        return vec![muted(empty_text(finder))];
    }
    finder
        .rows
        .iter()
        .enumerate()
        .skip(finder.offset)
        .take(usize::from(height))
        .map(|(at, row)| row_line(row, at == finder.selected))
        .collect()
}

/// What stands where the results would be.
fn empty_text(finder: &Finder) -> String {
    match &finder.index {
        IndexState::Loading => t!("reading").into_owned(),
        IndexState::NoHome => t!("no_home").into_owned(),
        IndexState::Missing => t!("missing").into_owned(),
        IndexState::Unreadable(error) => t!("unreadable", error = clean(error)).into_owned(),
        IndexState::Ready(_) if finder.query.trim().is_empty() => t!("type_to_search").into_owned(),
        IndexState::Ready(_) if finder.query_error.is_some() => String::new(),
        IndexState::Ready(_) => t!("no_matches").into_owned(),
    }
}

/// One result: the name, and the folder it is in. A folder ends in a slash.
fn row_line(row: &Row, selected: bool) -> Line<'static> {
    let name = row.path.rsplit('/').next().unwrap_or(&row.path);
    let folder = row.path.strip_suffix(name).unwrap_or("");
    let slash = if row.kind == Kind::Directory { "/" } else { "" };
    let line = Line::from(vec![
        Span::styled(
            format!("  {}{slash}", clean(name)),
            Style::new()
                .fg(palette::text())
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!("  {}", clean(folder)),
            Style::new().fg(palette::muted()),
        ),
    ]);
    if selected {
        line.style(Style::new().bg(palette::surface()))
    } else {
        line
    }
}

#[cfg(test)]
mod tests;
