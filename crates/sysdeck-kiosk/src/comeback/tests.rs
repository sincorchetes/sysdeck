use super::*;

const LIMIT: Duration = Duration::from_secs(10);

fn at(start: Instant, seconds: u64) -> Instant {
    start + Duration::from_secs(seconds)
}

#[test]
fn nothing_is_waited_for_until_the_card_fails() {
    let mut comeback = Comeback::new(LIMIT);
    assert!(!comeback.waiting());
    let start = Instant::now();
    assert_eq!(comeback.failed(start), Verdict::Retry);
    assert!(comeback.waiting());
}

#[test]
fn the_card_is_waited_for_up_to_the_limit_counted_from_the_first_failure() {
    let mut comeback = Comeback::new(LIMIT);
    let start = Instant::now();
    assert_eq!(comeback.failed(start), Verdict::Retry);
    assert_eq!(comeback.failed(at(start, 1)), Verdict::Retry);
    assert_eq!(comeback.failed(at(start, 9)), Verdict::Retry);
    // A second less than the limit is not it; the limit itself is.
    assert_eq!(
        comeback.failed(start + LIMIT - Duration::from_millis(1)),
        Verdict::Retry
    );
    assert_eq!(comeback.failed(at(start, 10)), Verdict::GiveUp);
    assert_eq!(comeback.failed(at(start, 60)), Verdict::GiveUp);
}

#[test]
fn a_card_that_came_back_starts_the_next_wait_from_the_next_failure() {
    let mut comeback = Comeback::new(LIMIT);
    let start = Instant::now();
    comeback.failed(start);
    comeback.done();
    assert!(!comeback.waiting());
    // Long after the first wait: it is a new one, and it has all its time.
    assert_eq!(comeback.failed(at(start, 100)), Verdict::Retry);
    assert_eq!(comeback.failed(at(start, 109)), Verdict::Retry);
    assert_eq!(comeback.failed(at(start, 110)), Verdict::GiveUp);
}

#[test]
fn a_clock_that_goes_back_is_no_time_passed() {
    let mut comeback = Comeback::new(LIMIT);
    let start = Instant::now();
    comeback.failed(at(start, 5));
    assert_eq!(comeback.failed(start), Verdict::Retry);
}

#[test]
fn no_limit_is_a_card_that_is_not_waited_for_at_all() {
    let mut comeback = Comeback::new(Duration::ZERO);
    assert_eq!(comeback.failed(Instant::now()), Verdict::GiveUp);
}
