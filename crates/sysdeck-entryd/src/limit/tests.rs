use super::*;

const MINUTE: Duration = Duration::from_secs(60);

fn seconds(n: u64) -> Duration {
    Duration::from_secs(n)
}

#[test]
fn as_many_as_the_limit_go_at_once_and_the_next_waits_for_the_oldest_to_be_a_minute_old() {
    let mut limit = Limit::new(2, MINUTE);
    let start = Instant::now();

    assert_eq!(limit.admit(start), Duration::ZERO);
    assert_eq!(limit.admit(start + seconds(10)), Duration::ZERO);
    assert_eq!(limit.admit(start + seconds(20)), seconds(40));
    // The one that waited is counted from when it is served.
    assert_eq!(limit.admit(start + seconds(60)), seconds(10));
    assert_eq!(limit.admit(start + seconds(75)), seconds(45));
}

#[test]
fn what_is_older_than_the_stretch_no_longer_counts() {
    let mut limit = Limit::new(2, MINUTE);
    let start = Instant::now();
    limit.admit(start);
    limit.admit(start);

    assert_eq!(limit.admit(start + MINUTE), Duration::ZERO);
    assert_eq!(limit.admit(start + MINUTE), Duration::ZERO);
    assert_eq!(limit.admit(start + MINUTE), MINUTE);
}
