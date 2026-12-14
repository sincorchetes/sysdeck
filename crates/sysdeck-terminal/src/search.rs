//! Looking for text in the history and the screen of one pane.
//!
//! What is searched is what a program printed, so nothing of it is trusted: the query and the
//! matches are bounded, and the text is only compared. Lines are counted from the oldest one
//! kept, as in [`crate::selection`], and a match lies inside one row of the screen.

use ratatui::{buffer::Buffer, layout::Rect};
use sysdeck_panel::palette;

use crate::{screen::Screen, session::Size};

/// The most characters of what is looked for.
pub const LONGEST_QUERY: usize = 64;

/// The most matches kept: a one-letter query on a full history would find hundreds of thousands.
const MOST_MATCHES: usize = 5000;

/// Where a match is, in cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Found {
    pub line: usize,
    pub col: u16,
    pub width: u16,
}

/// One row of the screen as characters, and the cell each one starts at and takes.
struct Row {
    chars: Vec<char>,
    cells: Vec<(u16, u16)>,
}

#[derive(Debug, Default)]
pub struct Search {
    query: String,
    found: Vec<Found>,
    /// Which of `found` is the one shown.
    current: usize,
    /// What the program printed since the matches were looked for.
    stale: bool,
}

impl Search {
    pub fn query(&self) -> &str {
        &self.query
    }

    pub fn count(&self) -> usize {
        self.found.len()
    }

    /// The number of the match shown, from 1, if there is one.
    pub fn position(&self) -> Option<usize> {
        (!self.found.is_empty()).then(|| self.current.saturating_add(1))
    }

    /// The program printed something: the lines may have moved.
    pub fn mark_stale(&mut self) {
        self.stale = true;
    }

    pub fn push(&mut self, c: char, screen: &mut Screen) {
        if self.query.chars().count() < LONGEST_QUERY && !c.is_control() {
            self.query.push(c);
            self.look_for_newest(screen);
        }
    }

    pub fn pop(&mut self, screen: &mut Screen) {
        self.query.pop();
        self.look_for_newest(screen);
    }

    /// Goes to the match before the one shown, and round to the last from the first.
    pub fn older(&mut self, screen: &mut Screen) {
        self.step(screen, false);
    }

    /// Goes to the match after the one shown, and round to the first from the last.
    pub fn newer(&mut self, screen: &mut Screen) {
        self.step(screen, true);
    }

    /// Looks again if the program printed since, keeping the place if it can.
    pub fn refresh(&mut self, screen: &mut Screen) {
        if std::mem::take(&mut self.stale) {
            self.found = find(screen, &self.query);
            self.current = self.current.min(self.found.len().saturating_sub(1));
        }
    }

    fn look_for_newest(&mut self, screen: &mut Screen) {
        self.stale = false;
        self.found = find(screen, &self.query);
        self.current = self.found.len().saturating_sub(1);
        self.reveal(screen);
    }

    fn step(&mut self, screen: &mut Screen, forward: bool) {
        self.refresh(screen);
        let count = self.found.len();
        if count == 0 {
            return;
        }
        self.current = if forward {
            self.current.saturating_add(1) % count
        } else {
            self.current
                .checked_sub(1)
                .unwrap_or(count.saturating_sub(1))
        };
        self.reveal(screen);
    }

    /// Scrolls so that the match shown is in the middle of the pane.
    fn reveal(&self, screen: &mut Screen) {
        if let Some(found) = self.found.get(self.current) {
            let half = usize::from(screen.size().rows) / 2;
            screen.show_from(found.line.saturating_sub(half));
        }
    }

    /// Marks the matches in `buffer`, where the screen of `size` was drawn at `area` with
    /// `top` as the line on its first row; the one shown in the accent.
    pub fn paint(&self, buffer: &mut Buffer, area: Rect, size: Size, top: usize) {
        for (index, found) in self.found.iter().enumerate() {
            let Some(row) = found.line.checked_sub(top) else {
                continue;
            };
            let Ok(row) = u16::try_from(row) else {
                continue;
            };
            if row >= size.rows.min(area.height) {
                continue;
            }
            let color = if index == self.current {
                palette::accent()
            } else {
                palette::warn()
            };
            let end = found.col.saturating_add(found.width).min(area.width);
            for col in found.col..end {
                buffer[(area.x.saturating_add(col), area.y.saturating_add(row))]
                    .set_bg(color)
                    .set_fg(palette::base());
            }
        }
    }
}

/// Every row of the history and the screen, from the oldest. The view is left where it was.
fn rows(screen: &mut Screen) -> Vec<Row> {
    let shown = screen.offset();
    let height = screen.size().rows;
    let total = screen
        .view()
        .scrollback_len()
        .saturating_add(usize::from(height));
    let mut rows = Vec::new();
    let mut line = 0;
    while line < total {
        screen.show_from(line);
        let top = screen.top_line();
        let view = screen.view();
        let cols = view.size().1.get();
        for row in 0..height {
            if top.saturating_add(usize::from(row)) >= line {
                rows.push(read_row(view, row, cols));
            }
        }
        line = top.saturating_add(usize::from(height));
    }
    screen.set_offset(shown);
    rows
}

fn read_row(view: &vt100::Screen, row: u16, cols: u16) -> Row {
    let mut read = Row {
        chars: Vec::new(),
        cells: Vec::new(),
    };
    for col in 0..cols {
        let Some(cell) = view.cell(row, col) else {
            continue;
        };
        if cell.is_wide_continuation() {
            continue;
        }
        let width = if cell.is_wide() { 2 } else { 1 };
        let text = if cell.has_contents() {
            cell.contents()
        } else {
            " "
        };
        for c in text.chars() {
            read.chars.push(c);
            read.cells.push((col, width));
        }
    }
    read
}

/// Where `query` is, in reading order. Small letters match capitals too, unless the query has
/// a capital of its own.
fn find(screen: &mut Screen, query: &str) -> Vec<Found> {
    let wanted: Vec<char> = query.chars().collect();
    if wanted.is_empty() {
        return Vec::new();
    }
    let fold = !wanted.iter().any(|c| c.is_uppercase());
    let same = |a: char, b: char| {
        if fold {
            a.eq_ignore_ascii_case(&b)
        } else {
            a == b
        }
    };
    let mut found = Vec::new();
    for (line, row) in rows(screen).iter().enumerate() {
        let mut at: usize = 0;
        while at.saturating_add(wanted.len()) <= row.chars.len() {
            let here = row.chars.get(at..at.saturating_add(wanted.len()));
            let is_match =
                here.is_some_and(|here| here.iter().zip(&wanted).all(|(a, b)| same(*a, *b)));
            if !is_match {
                at = at.saturating_add(1);
                continue;
            }
            let last = at.saturating_add(wanted.len()).saturating_sub(1);
            if let (Some(&(col, _)), Some(&(end, width))) = (row.cells.get(at), row.cells.get(last))
            {
                found.push(Found {
                    line,
                    col,
                    width: end.saturating_add(width).saturating_sub(col),
                });
            }
            if found.len() >= MOST_MATCHES {
                return found;
            }
            at = at.saturating_add(wanted.len());
        }
    }
    found
}

#[cfg(test)]
mod tests;
