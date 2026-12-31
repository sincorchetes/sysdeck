use super::*;

/// A refresh at 60 Hz, rounded to the microsecond.
const REFRESH: Duration = Duration::from_micros(16_667);

fn us(micros: u64) -> Duration {
    Duration::from_micros(micros)
}

fn ms(millis: u64) -> Duration {
    Duration::from_millis(millis)
}

fn late(millis: &str) -> Late {
    let late = Late::from_value(OsStr::new(millis));
    assert!(late.is_some(), "{millis:?} is a budget that can be");
    late.unwrap_or(Late {
        asked: Duration::ZERO,
        budget: Duration::ZERO,
        aimed: None,
        on_time: 0,
    })
}

#[test]
fn the_budget_is_whole_milliseconds_from_one_to_fifty() {
    assert_eq!(late("4").budget, ms(4));
    assert_eq!(late(" 50 ").budget, ms(50));
    for refused in ["0", "51", "-3", "4.5", "", "four"] {
        assert_eq!(Late::from_value(OsStr::new(refused)), None, "{refused:?}");
    }
}

#[test]
fn the_next_frame_is_drawn_the_budget_before_the_next_vblank() {
    let mut late = late("4");
    // Seen at 100 ms, looked at 1 ms later: the next vblank is at 116.667, drawn at 112.667.
    assert_eq!(late.seen(ms(100), REFRESH, ms(101)), Some(us(11_667)));
}

#[test]
fn a_frame_seen_too_late_to_wait_is_drawn_at_once() {
    let mut late = late("4");
    assert_eq!(late.seen(ms(100), REFRESH, ms(113)), None);
}

#[test]
fn a_budget_of_a_whole_refresh_draws_at_once() {
    let mut late = late("17");
    assert_eq!(late.seen(ms(100), REFRESH, ms(100)), None);
}

/// Seen at 100 ms, drawn before the vblank after (116.667) and seen on the one after that.
fn on_time_then_late(late: &mut Late) {
    late.seen(ms(100), REFRESH, ms(100));
    late.drawn(us(115_667), true);
    late.seen(us(133_334), REFRESH, us(133_334));
}

#[test]
fn a_frame_a_vblank_late_doubles_the_budget_up_to_a_refresh() {
    let mut late = late("4");
    on_time_then_late(&mut late);
    assert_eq!(late.budget, ms(8));
    on_time_then_late(&mut late);
    on_time_then_late(&mut late);
    assert_eq!(late.budget, REFRESH);
}

#[test]
fn a_frame_on_time_keeps_the_budget() {
    let mut late = late("4");
    late.seen(ms(100), REFRESH, ms(100));
    late.drawn(us(112_667), true);
    // The card says a little after the vblank: still on it.
    late.seen(us(116_967), REFRESH, us(117_667));
    assert_eq!(late.budget, ms(4));
}

#[test]
fn a_frame_drawn_after_its_vblank_or_not_queued_says_nothing() {
    let mut late = late("4");
    late.seen(ms(100), REFRESH, ms(100));
    late.drawn(us(117_667), true);
    late.seen(us(133_334), REFRESH, us(133_334));
    assert_eq!(late.budget, ms(4));
    late.drawn(us(133_334), false);
    late.seen(ms(200), REFRESH, ms(200));
    assert_eq!(late.budget, ms(4));
}

#[test]
fn a_budget_that_grew_is_halved_after_enough_frames_on_time() {
    let mut late = late("4");
    on_time_then_late(&mut late);
    assert_eq!(late.budget, ms(8));
    let mut seen = ms(1_000);
    late.drawn(seen, false);
    late.seen(seen, REFRESH, seen);
    for _ in 0..SHRINK_AFTER {
        late.drawn(seen.saturating_add(ms(1)), true);
        seen = seen.saturating_add(REFRESH);
        late.seen(seen, REFRESH, seen);
    }
    assert_eq!(late.budget, ms(4));
}
