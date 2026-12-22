#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use sysdeck_backup_state::{STALE_AFTER, reference, stale};

const NOW: u64 = 1_800_000_000;
const DAY: u64 = 86_400;

#[test]
fn it_is_twice_the_period_of_the_weekly_timer() {
    assert_eq!(STALE_AFTER, 14 * DAY);
}

#[test]
fn two_weeks_to_the_second_is_not_yet_and_one_second_more_is() {
    assert!(!stale(NOW, NOW));
    assert!(!stale(NOW, NOW - 7 * DAY), "a week, the period");
    assert!(!stale(NOW, NOW - STALE_AFTER + 1));
    assert!(!stale(NOW, NOW - STALE_AFTER), "exactly two weeks");
    assert!(stale(NOW, NOW - STALE_AFTER - 1));
    assert!(stale(NOW, NOW - 30 * DAY));
    assert!(stale(NOW, 0));
}

#[test]
fn a_time_in_the_future_is_never_a_reason_to_say_that_it_stopped() {
    assert!(!stale(NOW, NOW + 1));
    assert!(!stale(NOW, NOW + 100 * DAY));
    assert!(!stale(NOW, u64::MAX));
    assert!(!stale(0, 0));
    assert!(stale(u64::MAX, 0));
}

#[test]
fn the_age_is_counted_from_the_last_round_that_ran_and_else_from_the_pin_and_else_from_nothing() {
    assert_eq!(
        reference(Some(5), Some(9)),
        Some(5),
        "the round, not the pin"
    );
    assert_eq!(reference(None, Some(9)), Some(9), "no round ever ran");
    assert_eq!(reference(Some(5), None), Some(5));
    assert_eq!(reference(None, None), None, "nothing is expected then");
}
