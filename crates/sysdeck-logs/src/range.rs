//! A time range typed by choosing: moments in UTC, to the minute.

use sysdeck_core::system_settings::{civil_from_days, days_from_civil};

const MINUTE: u64 = 60_000_000;
const YEARS: (i64, i64) = (1970, 2999);

/// What is shown between two moments, in microseconds since the epoch; either end may be open.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Range {
    pub since: Option<u64>,
    pub until: Option<u64>,
}

impl Range {
    pub fn is_open(self) -> bool {
        self.since.is_none() && self.until.is_none()
    }
}

/// The parts of a moment, in the order they are chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Moment {
    pub year: i64,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
}

pub const PARTS: usize = 5;

impl Moment {
    pub fn at(microseconds: u64) -> Self {
        let minutes = microseconds / MINUTE;
        let (days, of_day) = (minutes / 1440, minutes % 1440);
        let (year, month, day) = civil_from_days(i64::try_from(days).unwrap_or(0));
        Self {
            year: year.clamp(YEARS.0, YEARS.1),
            month,
            day,
            hour: u32::try_from(of_day / 60).unwrap_or(0),
            minute: u32::try_from(of_day % 60).unwrap_or(0),
        }
    }

    /// The first microsecond of the minute.
    pub fn microseconds(self) -> u64 {
        let days = u64::try_from(days_from_civil(self.year, self.month, self.day)).unwrap_or(0);
        (days * 1440 + u64::from(self.hour) * 60 + u64::from(self.minute)) * MINUTE
    }

    /// The last microsecond of the minute, for the end of a range.
    pub fn last_microsecond(self) -> u64 {
        self.microseconds() + MINUTE - 1
    }

    pub fn part(self, part: usize) -> i64 {
        match part {
            0 => self.year,
            1 => self.month.into(),
            2 => self.day.into(),
            3 => self.hour.into(),
            _ => self.minute.into(),
        }
    }

    fn bounds(self, part: usize) -> (i64, i64) {
        match part {
            0 => YEARS,
            1 => (1, 12),
            2 => (1, days_in(self.year, self.month).into()),
            3 => (0, 23),
            _ => (0, 59),
        }
    }

    /// Puts `value` in a part, kept inside what the part takes; the day stays inside its month.
    pub fn set(&mut self, part: usize, value: i64) {
        let (low, high) = self.bounds(part);
        let value = value.clamp(low, high);
        let small = u32::try_from(value).unwrap_or(0);
        match part {
            0 => self.year = value,
            1 => self.month = small,
            2 => self.day = small,
            3 => self.hour = small,
            _ => self.minute = small,
        }
        self.day = self.day.min(days_in(self.year, self.month));
    }

    /// One up or down, going round at the ends.
    pub fn step(&mut self, part: usize, delta: i64) {
        let (low, high) = self.bounds(part);
        let span = high - low + 1;
        self.set(part, low + (self.part(part) - low + delta).rem_euclid(span));
    }
}

fn days_in(year: i64, month: u32) -> u32 {
    let next = if month == 12 {
        days_from_civil(year + 1, 1, 1)
    } else {
        days_from_civil(year, month + 1, 1)
    };
    u32::try_from(next - days_from_civil(year, month, 1)).unwrap_or(28)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_moment_goes_to_its_parts_and_back() {
        let moment = Moment::at(1_780_000_000_000_000);
        assert_eq!(
            (
                moment.year,
                moment.month,
                moment.day,
                moment.hour,
                moment.minute
            ),
            (2026, 5, 28, 20, 26)
        );
        assert_eq!(Moment::at(moment.microseconds()), moment);
        assert_eq!(Moment::at(moment.last_microsecond()), moment);
    }

    #[test]
    fn parts_go_round_and_the_day_stays_in_its_month() {
        let mut moment = Moment::at(0);
        moment.set(0, 2028);
        moment.set(2, 31);
        moment.step(1, 1);
        assert_eq!((moment.month, moment.day), (2, 29), "a leap year");
        moment.step(1, -2);
        assert_eq!(moment.month, 12);
        moment.step(3, -1);
        assert_eq!(moment.hour, 23);
        moment.set(4, 99);
        assert_eq!(moment.minute, 59);
    }

    #[test]
    fn a_range_with_no_end_is_open() {
        assert!(Range::default().is_open());
        assert!(
            !Range {
                since: Some(1),
                until: None
            }
            .is_open()
        );
    }
}
