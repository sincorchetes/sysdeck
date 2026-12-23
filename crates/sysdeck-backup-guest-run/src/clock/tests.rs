use super::*;

#[test]
fn a_fake_clock_moves_when_told_and_when_slept_on_and_not_otherwise() {
    let clock = FakeClock::new(1_000);
    assert_eq!((clock.now_ms(), clock.unix()), (0, 1_000));
    clock.advance(1_500);
    assert_eq!((clock.now_ms(), clock.unix()), (1_500, 1_001));
    clock.sleep_ms(500);
    assert_eq!((clock.now_ms(), clock.unix()), (2_000, 1_002));
    clock.sleep_ms(0);
    assert_eq!(clock.now_ms(), 2_000);
    assert_eq!(FakeClock::default().unix(), 0);
}

#[test]
fn the_unix_second_is_the_start_plus_whole_seconds() {
    let clock = FakeClock::new(10);
    for (ms, unix) in [(999, 10), (1_000, 11), (1_999, 11), (2_000, 12)] {
        let clock_at = FakeClock::new(10);
        clock_at.advance(ms);
        assert_eq!(clock_at.unix(), unix, "{ms}");
    }
    assert_eq!(clock.unix(), 10);
}

#[test]
fn the_real_clock_goes_forward_sleeps_and_says_a_plausible_date() {
    let clock = SystemClock::new();
    let before = clock.now_ms();
    clock.sleep_ms(20);
    assert!(clock.now_ms() >= before + 20);
    // After 2020 and before the year 3000.
    assert!((1_577_836_800..32_503_680_000).contains(&clock.unix()));
    assert!(SystemClock::default().now_ms() < 10_000);
}
