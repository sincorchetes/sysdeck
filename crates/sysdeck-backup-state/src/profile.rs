//! The profile of the calendar: `/etc/sysdeck/backup-schedule`, a file of root's, optional and
//! strict (as the policy of retention is): one `key=value` a line, `#` for comments; a key that is
//! not known or is given twice, a value that is not plain digits or is out of its bounds, and a set
//! that does not fit together are refused, and then nothing is scheduled.
//!
//! - `interval_hours`: how long after a good copy another is due (1 to 744, a month). Default 24.
//! - `max_age_hours`: how old the last good copy may be before the volume is *late* (from the
//!   interval up to a year). Default the greater of twice the interval and 48 hours, so that a
//!   laptop that is away for a weekend does not raise anything.
//! - `retry_hours`: how long after a failure the next try waits (1 to 168, and not more than the
//!   interval). Default 6, or the interval if that is shorter: a disk that is full does not make a
//!   snapshot every hour.

use crate::error::StateError;

const HOUR: u64 = 3600;
const DEFAULT_INTERVAL: u64 = 24;
const DEFAULT_RETRY: u64 = 6;
const MIN_MAX_AGE: u64 = 48;
const MAX_INTERVAL: u64 = 24 * 31;
const MAX_MAX_AGE: u64 = 24 * 365;
const MAX_RETRY: u64 = 168;

/// The times in seconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Profile {
    interval: u64,
    max_age: u64,
    retry: u64,
}

impl Default for Profile {
    fn default() -> Self {
        Self::from_hours(DEFAULT_INTERVAL, None, None).unwrap_or(Self {
            interval: DEFAULT_INTERVAL * HOUR,
            max_age: MIN_MAX_AGE * HOUR,
            retry: DEFAULT_RETRY * HOUR,
        })
    }
}

impl Profile {
    pub fn interval(&self) -> u64 {
        self.interval
    }

    pub fn max_age(&self) -> u64 {
        self.max_age
    }

    pub fn retry(&self) -> u64 {
        self.retry
    }

    fn from_hours(
        interval: u64,
        max_age: Option<u64>,
        retry: Option<u64>,
    ) -> Result<Self, StateError> {
        // An interval so long that twice it does not fit is refused below, whatever the age.
        let max_age = max_age.unwrap_or_else(|| interval.saturating_mul(2).max(MIN_MAX_AGE));
        let retry = retry.unwrap_or_else(|| DEFAULT_RETRY.min(interval));
        if !(1..=MAX_INTERVAL).contains(&interval) {
            return Err(StateError::Malformed("the interval is 1 to 744 hours"));
        }
        if !(interval..=MAX_MAX_AGE).contains(&max_age) {
            return Err(StateError::Malformed(
                "the age is the interval up to a year",
            ));
        }
        if !(1..=MAX_RETRY.min(interval)).contains(&retry) {
            return Err(StateError::Malformed(
                "the retry is 1 to 168 hours and within the interval",
            ));
        }
        let seconds = |hours: u64| {
            hours
                .checked_mul(HOUR)
                .ok_or(StateError::Malformed("hours that fit in seconds"))
        };
        Ok(Self {
            interval: seconds(interval)?,
            max_age: seconds(max_age)?,
            retry: seconds(retry)?,
        })
    }

    pub fn parse(text: &str) -> Result<Self, StateError> {
        let (mut interval, mut max_age, mut retry) = (None, None, None);
        // Split on the end of line and nothing else: a carriage return is part of a value, which is refused.
        for line in text
            .split('\n')
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
        {
            let (key, value) = line
                .split_once('=')
                .ok_or(StateError::Malformed("a line is key=value"))?;
            let slot = match key {
                "interval_hours" => &mut interval,
                "max_age_hours" => &mut max_age,
                "retry_hours" => &mut retry,
                _ => return Err(StateError::Malformed("a key of the profile")),
            };
            if slot.replace(hours(value)?).is_some() {
                return Err(StateError::Malformed("a key is given once"));
            }
        }
        Self::from_hours(interval.unwrap_or(DEFAULT_INTERVAL), max_age, retry)
    }
}

fn hours(value: &str) -> Result<u64, StateError> {
    let plain = !value.is_empty()
        && value.len() <= 5
        && value.bytes().all(|b| b.is_ascii_digit())
        && (value == "0" || !value.starts_with('0'));
    plain
        .then(|| value.parse().ok())
        .flatten()
        .ok_or(StateError::Malformed("a count of hours is plain digits"))
}
