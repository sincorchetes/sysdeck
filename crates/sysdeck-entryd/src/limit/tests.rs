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

/// A limit that many conversations a minute do not reach, to look at the other wait alone.
fn roomy() -> Limit {
    Limit::new(1000, MINUTE)
}

/// Ends `count` conversations with nobody logged in, each right when the last one was let in.
/// Returns when the last one ended.
fn nobody_times(limit: &mut Limit, start: Instant, count: u32) -> Instant {
    let mut now = start;
    for _ in 0..count {
        now += limit.admit(now);
        limit.ended(now, Ended::Nobody);
    }
    now
}

#[test]
fn two_conversations_with_nobody_logged_in_cost_nothing_and_the_third_makes_the_next_wait() {
    let mut limit = roomy();
    let start = Instant::now();
    limit.ended(start, Ended::Nobody);
    assert_eq!(limit.admit(start), Duration::ZERO);
    limit.ended(start, Ended::Nobody);
    assert_eq!(limit.admit(start), Duration::ZERO);
    limit.ended(start, Ended::Nobody);
    assert_eq!(limit.admit(start), seconds(5));
}

#[test]
fn the_wait_doubles_each_time_up_to_a_minute_and_stays_there() {
    let waits: Vec<u64> = (3..=10)
        .map(|count| {
            let mut limit = roomy();
            let then = nobody_times(&mut limit, Instant::now(), count);
            limit.admit(then).as_secs()
        })
        .collect();
    assert_eq!(waits, [5, 10, 20, 40, 60, 60, 60, 60]);
    // A great many of them do not overflow anything.
    let mut limit = roomy();
    let then = Instant::now();
    for _ in 0..100_000 {
        limit.ended(then, Ended::Nobody);
    }
    assert_eq!(limit.admit(then), MINUTE);
}

#[test]
fn the_wait_is_counted_from_when_the_last_one_ended() {
    let mut limit = roomy();
    let then = nobody_times(&mut limit, Instant::now(), 4);
    assert_eq!(limit.admit(then + seconds(4)), seconds(6));
    assert_eq!(limit.admit(then + seconds(10)), Duration::ZERO);
    assert_eq!(limit.admit(then + seconds(11)), Duration::ZERO);
}

#[test]
fn a_login_that_works_forgets_nothing_and_a_quarter_of_an_hour_forgets_them() {
    // Someone with an account of their own logs in after six wrong guesses at another one: the
    // wait they earned stays (finding A-37).
    let mut limit = roomy();
    let then = nobody_times(&mut limit, Instant::now(), 6);
    assert_eq!(limit.admit(then), seconds(40));
    limit.ended(then, Ended::LoggedIn);
    assert_eq!(limit.admit(then), seconds(40));
    // A session that failed after its login is a right password too: no more and no less.
    limit.ended(then, Ended::LoggedInThenFailed);
    assert_eq!(limit.admit(then), seconds(40));
    limit.ended(then, Ended::Nobody);
    assert_eq!(
        limit.admit(then),
        seconds(60),
        "and the next wrong one counts on from there"
    );

    let mut limit = roomy();
    let then = nobody_times(&mut limit, Instant::now(), 6);
    let later = then + seconds(15 * 60);
    assert_eq!(
        limit.admit(later - seconds(1)),
        Duration::ZERO,
        "the wait is long over"
    );
    assert_eq!(limit.admit(later), Duration::ZERO);
    // Forgotten: the next one that ends with nobody is the first again.
    limit.ended(later, Ended::Nobody);
    limit.ended(later, Ended::Nobody);
    assert_eq!(limit.admit(later), Duration::ZERO);
    limit.ended(later, Ended::Nobody);
    assert_eq!(limit.admit(later), seconds(5));
    // One second before, they would still have counted: six and one are seven.
    let mut limit = roomy();
    let then = nobody_times(&mut limit, Instant::now(), 6);
    let almost = then + seconds(15 * 60 - 1);
    limit.ended(almost, Ended::Nobody);
    assert_eq!(limit.admit(almost), MINUTE);
}

#[test]
fn the_longer_of_the_two_waits_is_the_one_that_is_waited() {
    let mut limit = Limit::new(1, MINUTE);
    let start = Instant::now();
    limit.admit(start);
    for _ in 0..3 {
        limit.ended(start, Ended::Nobody);
    }
    // Crowded for a minute, slowed for five seconds.
    assert_eq!(limit.admit(start), MINUTE);
    let mut limit = Limit::new(2, seconds(3));
    limit.admit(start);
    limit.admit(start);
    for _ in 0..3 {
        limit.ended(start, Ended::Nobody);
    }
    // Crowded for three seconds, slowed for five.
    assert_eq!(limit.admit(start), seconds(5));
}
