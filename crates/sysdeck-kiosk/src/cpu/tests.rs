use super::*;
use std::time::Instant;

#[test]
fn reads_user_and_system_time_apart() {
    let line = "42 (a b) c) S 1 2 3 4 5 6 7 8 9 10 111 222 0 0 20 0";
    assert_eq!(
        parse_stat(line),
        Some(Ticks {
            user: 111,
            system: 222
        })
    );
}

#[test]
fn a_short_line_is_none() {
    assert_eq!(parse_stat("42 (x) S 1 2"), None);
    assert_eq!(parse_stat("nothing"), None);
}

#[test]
fn a_field_that_is_not_a_number_is_none() {
    let line = "42 (x) S 1 2 3 4 5 6 7 8 9 10 abc 222 0";
    assert_eq!(parse_stat(line), None);
}

#[test]
fn since_subtracts_each_part_and_never_goes_below_zero() {
    let after = Ticks {
        user: 10,
        system: 7,
    };
    let before = Ticks { user: 4, system: 9 };
    assert_eq!(after.since(before), Ticks { user: 6, system: 0 });
}

#[test]
fn the_share_is_ticks_over_wall_time_for_each_part() {
    let share = share(
        Ticks {
            user: 100,
            system: 50,
        },
        Duration::from_secs(10),
    );
    assert!((share.user - 10.0).abs() < 1e-9);
    assert!((share.system - 5.0).abs() < 1e-9);
    assert!((share.total() - 15.0).abs() < 1e-9);
}

#[test]
fn no_ticks_is_no_share() {
    let none = share(Ticks::default(), Duration::from_secs(1));
    assert!(none.total().abs() < 1e-9);
}

#[test]
fn the_time_of_this_process_grows_when_it_works() {
    let before = ticks();
    let started = Instant::now();
    let mut sum = 0u64;
    while started.elapsed() < Duration::from_millis(60) {
        sum = sum.wrapping_add(std::hint::black_box(1));
    }
    assert!(sum > 0);
    let after = ticks();
    assert!(before.is_some());
    let grown = |t: Option<Ticks>| t.map(|t| t.user + t.system);
    assert!(grown(after) > grown(before));
}
