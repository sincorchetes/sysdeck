//! What the service takes from its environment, read in one place and in functions that take
//! the values, so that they can be tried.

use std::time::Duration;

pub use sysdeck_core::keyring::vault_folder;

/// Minutes unused before it locks, if nothing says otherwise.
pub const DEFAULT_IDLE_MINUTES: u64 = 15;

/// The time unused before it locks: `minutes` is what the variable says, `0` is never, and
/// something that is not a number is the default.
pub fn idle_limit(minutes: Option<&str>) -> Option<Duration> {
    let minutes = minutes
        .and_then(|minutes| minutes.trim().parse().ok())
        .unwrap_or(DEFAULT_IDLE_MINUTES);
    (minutes > 0).then(|| Duration::from_secs(minutes.saturating_mul(60)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_idle_time_is_in_minutes_with_fifteen_by_default_and_zero_for_never() {
        let minutes = |n: u64| Some(Duration::from_secs(n * 60));
        assert_eq!(idle_limit(None), minutes(15));
        assert_eq!(idle_limit(Some("5")), minutes(5));
        assert_eq!(idle_limit(Some(" 1 ")), minutes(1));
        assert_eq!(idle_limit(Some("0")), None);
        assert_eq!(idle_limit(Some("soon")), minutes(15));
        assert_eq!(idle_limit(Some("-3")), minutes(15));
        assert_eq!(
            idle_limit(Some("18446744073709551615")),
            Some(Duration::from_secs(u64::MAX))
        );
    }
}
