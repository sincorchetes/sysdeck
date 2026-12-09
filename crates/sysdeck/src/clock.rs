//! The date and time of the system, for the line at the bottom of the screen.

use std::time::Duration;

use jiff::{ZonedDateTime, civil::Date};

/// The local date and time, to the minute.
pub fn now() -> String {
    format(&ZonedDateTime::now())
}

/// Today's date, in the local time zone.
pub fn today() -> Date {
    ZonedDateTime::now().date()
}

/// How long until what `now` says changes.
pub fn until_next_minute() -> Duration {
    left_in_minute(&ZonedDateTime::now())
}

fn format(time: &ZonedDateTime) -> String {
    time.strftime("%Y-%m-%d %H:%M %Z").to_string()
}

fn left_in_minute(time: &ZonedDateTime) -> Duration {
    let second = u64::from(time.second().unsigned_abs());
    // At least a second, so a leap second cannot make the loop spin.
    Duration::from_secs(60_u64.saturating_sub(second).max(1))
}

#[cfg(test)]
mod tests;
