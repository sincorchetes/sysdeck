#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use sysdeck_backup_state::Profile;

const H: u64 = 3600;

fn parse(text: &str) -> (u64, u64, u64) {
    let p = Profile::parse(text).unwrap();
    (p.interval(), p.max_age(), p.retry())
}

#[test]
fn with_nothing_said_a_day_two_days_and_six_hours() {
    assert_eq!(parse(""), (24 * H, 48 * H, 6 * H));
    assert_eq!(parse("# a day\n\n"), (24 * H, 48 * H, 6 * H));
    let p = Profile::default();
    assert_eq!(
        (p.interval(), p.max_age(), p.retry()),
        (24 * H, 48 * H, 6 * H)
    );
}

#[test]
fn what_is_not_said_follows_from_the_interval() {
    assert_eq!(
        parse("interval_hours=6\n"),
        (6 * H, 48 * H, 6 * H),
        "the age is at least 48 hours"
    );
    assert_eq!(
        parse("interval_hours=1\n"),
        (H, 48 * H, H),
        "and the retry is not longer than the interval"
    );
    assert_eq!(parse("interval_hours=3\n"), (3 * H, 48 * H, 3 * H));
    assert_eq!(
        parse("interval_hours=48\n"),
        (48 * H, 96 * H, 6 * H),
        "twice the interval, when that is more"
    );
    assert_eq!(
        parse("interval_hours=24\nretry_hours=2\n"),
        (24 * H, 48 * H, 2 * H)
    );
    assert_eq!(
        parse("interval_hours=24\nmax_age_hours=30\n"),
        (24 * H, 30 * H, 6 * H)
    );
}

#[test]
fn the_bounds_are_the_ones_of_the_record() {
    assert_eq!(parse("interval_hours=744\n").0, 744 * H);
    assert!(Profile::parse("interval_hours=745\n").is_err());
    assert!(Profile::parse("interval_hours=0\n").is_err());
    assert_eq!(parse("max_age_hours=8760\n").1, 8760 * H);
    assert!(Profile::parse("max_age_hours=8761\n").is_err());
    assert!(
        Profile::parse("interval_hours=24\nmax_age_hours=23\n").is_err(),
        "less than the interval"
    );
    assert_eq!(
        parse("interval_hours=24\nmax_age_hours=24\n").1,
        24 * H,
        "the interval itself is allowed"
    );
    assert_eq!(parse("interval_hours=200\nretry_hours=168\n").2, 168 * H);
    assert!(Profile::parse("interval_hours=200\nretry_hours=169\n").is_err());
    assert!(Profile::parse("retry_hours=0\n").is_err());
    assert!(
        Profile::parse("interval_hours=5\nretry_hours=6\n").is_err(),
        "longer than the interval"
    );
    assert_eq!(
        parse("interval_hours=6\nretry_hours=6\n").2,
        6 * H,
        "the interval itself is allowed"
    );
}

#[test]
fn anything_that_is_not_exactly_the_profile_is_refused() {
    for bad in [
        "interval_hours",
        "interval_hours=",
        "=24",
        "interval_hours = 24",
        "interval_hours=24 ",
        " interval_hours=24",
        "interval_hours=+24",
        "interval_hours=-24",
        "interval_hours=024",
        "interval_hours=2.5",
        "interval_hours=24h",
        "interval_hours=100000",
        "interval_hours=24\r\n",
        "interval_hours=24\ninterval_hours=12",
        "interval=24",
        "INTERVAL_HOURS=24",
        "interval_hours=24=1",
        "hours=1",
    ] {
        assert!(Profile::parse(bad).is_err(), "{bad:?}");
    }
}
