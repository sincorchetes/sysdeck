use super::*;
use std::time::{Duration, Instant};

#[test]
fn reads_user_and_system_time() {
    let line = "42 (a b) c) S 1 2 3 4 5 6 7 8 9 10 111 222 0 0 20 0";
    assert_eq!(parse_stat(line), Some(333));
}

#[test]
fn a_short_line_is_none() {
    assert_eq!(parse_stat("42 (x) S 1 2"), None);
    assert_eq!(parse_stat("nothing"), None);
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
    assert!(after > before);
}
