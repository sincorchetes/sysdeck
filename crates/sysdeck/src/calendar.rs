//! The calendar that opens from the clock at the bottom of the screen: one month at a time,
//! weeks starting on Monday and numbered as ISO 8601 numbers them, with the keys to go to the
//! months and years before and after and back to today.
//!
//! It holds no time of its own: whoever opens it says what day today is.

use crossterm::event::KeyCode;
use jiff::{Span, ToSpan, civil::Date};

/// Rows of weeks a month may need.
pub const WEEK_ROWS: usize = 6;

/// One row of the month: the ISO number of its week and what is on each weekday, Monday first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Week {
    pub number: Option<i8>,
    pub days: [Option<i8>; 7],
}

#[derive(Debug, Clone, Copy)]
struct Shown {
    today: Date,
    /// The first day of the month that is on screen.
    month: Date,
}

#[derive(Debug, Default)]
pub struct Calendar {
    shown: Option<Shown>,
}

impl Calendar {
    pub fn is_open(&self) -> bool {
        self.shown.is_some()
    }

    /// Opens it on the month of `today`.
    pub fn open(&mut self, today: Date) {
        self.shown = Some(Shown {
            today,
            month: today.first_of_month(),
        });
    }

    pub fn close(&mut self) {
        self.shown = None;
    }

    /// A key while it is open. Nothing reaches what is under it.
    pub fn handle_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q' | ' ') => self.close(),
            KeyCode::Left | KeyCode::Char('h') => self.shift(1.month().negate()),
            KeyCode::Right | KeyCode::Char('l') => self.shift(1.month()),
            KeyCode::Up | KeyCode::PageUp | KeyCode::Char('k') => self.shift(1.year().negate()),
            KeyCode::Down | KeyCode::PageDown | KeyCode::Char('j') => self.shift(1.year()),
            KeyCode::Home | KeyCode::Char('t') => {
                if let Some(shown) = &mut self.shown {
                    shown.month = shown.today.first_of_month();
                }
            }
            _ => {}
        }
    }

    /// The first day of the month on screen.
    pub fn month(&self) -> Option<Date> {
        self.shown.map(|s| s.month)
    }

    /// Today, if it is in the month on screen: its day.
    pub fn today_in_month(&self) -> Option<i8> {
        let shown = self.shown?;
        (shown.today.first_of_month() == shown.month).then(|| shown.today.day())
    }

    /// The weeks of the month on screen, always [`WEEK_ROWS`] of them.
    pub fn weeks(&self) -> Vec<Week> {
        let Some(first) = self.month() else {
            return vec![];
        };
        let lead = usize::try_from(first.weekday().to_monday_zero_offset()).unwrap_or(0);
        let length = usize::try_from(first.days_in_month()).unwrap_or(0);
        (0..WEEK_ROWS)
            .map(|row| {
                let mut week = Week {
                    number: None,
                    days: [None; 7],
                };
                for (column, cell) in week.days.iter_mut().enumerate() {
                    let at = row * 7 + column;
                    let Some(day) = at.checked_sub(lead).filter(|d| *d < length) else {
                        continue;
                    };
                    *cell = i8::try_from(day + 1).ok();
                    if week.number.is_none() {
                        week.number = cell
                            .and_then(|d| Date::new(first.year(), first.month(), d).ok())
                            .map(|date| date.iso_week_date().week());
                    }
                }
                week
            })
            .collect()
    }

    /// Moves the month on screen; at the end of the calendar it stays where it is.
    fn shift(&mut self, span: Span) {
        if let Some(shown) = &mut self.shown
            && let Ok(month) = shown.month.checked_add(span)
        {
            shown.month = month;
        }
    }
}

#[cfg(test)]
mod tests;
