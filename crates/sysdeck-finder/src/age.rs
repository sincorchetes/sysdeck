//! How long ago the index was made, in the unit that says it best.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Age {
    Now,
    Minutes(u64),
    Hours(u64),
    Days(u64),
}

/// The age of a pass made at `scanned_at` (seconds of the clock since 1970) when it is `now`. A pass
/// that says it was made in the future (a clock that was set back) is taken for one made now.
pub fn age(scanned_at: u64, now: u64) -> Age {
    let seconds = now.saturating_sub(scanned_at);
    match seconds {
        0..60 => Age::Now,
        60..3600 => Age::Minutes(seconds / 60),
        3600..86_400 => Age::Hours(seconds / 3600),
        _ => Age::Days(seconds / 86_400),
    }
}

#[cfg(test)]
mod tests;
