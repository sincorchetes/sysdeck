//! Whether the machine has been quiet for long enough, and if not when to ask again.

use std::time::Duration;

#[derive(Debug, PartialEq, Eq)]
pub enum Verdict {
    Idle,
    Wait(Duration),
}

/// `quiet` is the time since the last input; `held`, that something asks to be left on.
pub fn verdict(after: Duration, quiet: Duration, held: bool) -> Verdict {
    if held {
        // A wait of nothing would fire again at once, over and over.
        return Verdict::Wait(after.max(Duration::from_secs(1)));
    }
    match after.checked_sub(quiet) {
        Some(left) if !left.is_zero() => Verdict::Wait(left),
        _ => Verdict::Idle,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINUTE: Duration = Duration::from_secs(60);

    #[test]
    fn input_in_between_asks_again_for_what_is_left() {
        let quiet = Duration::from_secs(45);
        assert_eq!(
            verdict(MINUTE, quiet, false),
            Verdict::Wait(Duration::from_secs(15))
        );
    }

    #[test]
    fn the_whole_time_with_no_input_is_idle() {
        assert_eq!(verdict(MINUTE, MINUTE, false), Verdict::Idle);
        assert_eq!(verdict(MINUTE, MINUTE * 3, false), Verdict::Idle);
    }

    #[test]
    fn held_is_never_idle() {
        assert_eq!(verdict(MINUTE, MINUTE * 3, true), Verdict::Wait(MINUTE));
    }

    #[test]
    fn held_with_a_wait_of_nothing_does_not_spin() {
        assert_eq!(
            verdict(Duration::ZERO, Duration::ZERO, true),
            Verdict::Wait(Duration::from_secs(1))
        );
    }
}
