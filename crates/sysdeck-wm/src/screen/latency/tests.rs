use std::time::SystemTime;

use super::*;

fn micros(value: u64) -> Duration {
    Duration::from_micros(value)
}

#[test]
fn an_input_a_commit_and_a_vblank_give_the_three_waits() {
    let mut latency = Latency::new();
    latency.input_at(micros(1_000));
    let mark = latency.committed_at(micros(3_500));
    latency.shown_at(mark, Some(micros(9_000)));
    assert_eq!(
        latency.summary(),
        "latency: input_to_commit n 1 median_us 2500 p99_us 2500 max_us 2500 \
         | commit_to_vblank n 1 median_us 5500 p99_us 5500 max_us 5500 \
         | input_to_vblank n 1 median_us 8000 p99_us 8000 max_us 8000 \
         | without_input 0 stale_input 0 clock_skipped 0 out_of_range 0"
    );
}

#[test]
fn of_several_inputs_before_a_frame_the_first_counts() {
    let mut latency = Latency::new();
    latency.input_at(micros(1_000));
    latency.input_at(micros(9_000));
    latency.input_at(micros(15_000));
    let mark = latency.committed_at(micros(16_000));
    latency.shown_at(mark, Some(micros(20_000)));
    let summary = latency.summary();
    assert!(
        summary.contains("input_to_commit n 1 median_us 15000"),
        "{summary}"
    );
    assert!(
        summary.contains("input_to_vblank n 1 median_us 19000"),
        "{summary}"
    );
}

#[test]
fn the_input_is_used_once_and_the_next_frame_has_none() {
    let mut latency = Latency::new();
    latency.input_at(micros(1_000));
    assert!(latency.has_input_waiting());
    latency.committed_at(micros(2_000));
    assert!(!latency.has_input_waiting());
    let mark = latency.committed_at(micros(20_000));
    latency.shown_at(mark, Some(micros(30_000)));
    let summary = latency.summary();
    assert!(summary.contains("input_to_commit n 1 "), "{summary}");
    assert!(summary.contains("input_to_vblank n 0 "), "{summary}");
    assert!(summary.contains("commit_to_vblank n 1 "), "{summary}");
    assert!(summary.contains("without_input 1 "), "{summary}");
}

#[test]
fn an_input_older_than_the_limit_is_counted_apart_and_not_measured() {
    let mut latency = Latency::new();
    latency.input_at(micros(1_000));
    let at = micros(1_000) + STALE + micros(1);
    let mark = latency.committed_at(at);
    latency.shown_at(mark, Some(at + micros(500)));
    let summary = latency.summary();
    assert!(summary.contains("input_to_commit n 0 "), "{summary}");
    assert!(summary.contains("stale_input 1 "), "{summary}");
    assert!(summary.contains("without_input 0 "), "{summary}");
}

#[test]
fn an_input_exactly_at_the_limit_still_counts() {
    let mut latency = Latency::new();
    latency.input_at(micros(1_000));
    latency.committed_at(micros(1_000) + STALE);
    let summary = latency.summary();
    assert!(summary.contains("input_to_commit n 1 "), "{summary}");
    assert!(summary.contains("stale_input 0 "), "{summary}");
}

#[test]
fn a_vblank_from_before_the_commit_is_counted_apart_and_not_measured() {
    let mut latency = Latency::new();
    latency.input_at(micros(1_000));
    let mark = latency.committed_at(micros(5_000));
    latency.shown_at(mark, Some(micros(4_999)));
    let summary = latency.summary();
    assert!(summary.contains("commit_to_vblank n 0 "), "{summary}");
    assert!(summary.contains("input_to_vblank n 0 "), "{summary}");
    assert!(summary.contains("out_of_range 1"), "{summary}");
}

#[test]
fn a_vblank_at_the_same_moment_as_the_commit_is_a_wait_of_nothing() {
    let mut latency = Latency::new();
    let mark = latency.committed_at(micros(5_000));
    latency.shown_at(mark, Some(micros(5_000)));
    let summary = latency.summary();
    assert!(
        summary.contains("commit_to_vblank n 1 median_us 0 "),
        "{summary}"
    );
    assert!(summary.contains("out_of_range 0"), "{summary}");
}

#[test]
fn a_vblank_with_no_monotonic_time_is_counted_apart_and_not_measured() {
    let mut latency = Latency::new();
    let mark = latency.committed_at(micros(5_000));
    latency.shown_at(mark, None);
    let summary = latency.summary();
    assert!(summary.contains("commit_to_vblank n 0 "), "{summary}");
    assert!(summary.contains("clock_skipped 1 "), "{summary}");
}

#[test]
fn only_the_monotonic_clock_of_the_card_is_trusted() {
    let at = micros(7);
    assert_eq!(vblank_time(DrmEventTime::Monotonic(at)), Some(at));
    assert_eq!(vblank_time(DrmEventTime::Monotonic(Duration::ZERO)), None);
    assert_eq!(
        vblank_time(DrmEventTime::Realtime(SystemTime::UNIX_EPOCH + at)),
        None
    );
}

#[test]
fn the_time_the_card_gives_with_a_vblank_is_the_one_that_ends_the_wait() {
    let metadata = |time| Some(DrmEventMetadata { time, sequence: 1 });
    let mut latency = Latency::new();
    let mark = latency.committed_at(micros(5_000));
    latency.shown(mark, metadata(DrmEventTime::Monotonic(micros(12_000))));
    let realtime = DrmEventTime::Realtime(SystemTime::UNIX_EPOCH + micros(12_000));
    let mark = latency.committed_at(micros(20_000));
    latency.shown(mark, metadata(realtime));
    let mark = latency.committed_at(micros(30_000));
    latency.shown(mark, None);
    let summary = latency.summary();
    assert!(
        summary.contains("commit_to_vblank n 1 median_us 7000 "),
        "{summary}"
    );
    assert!(summary.contains("clock_skipped 2 "), "{summary}");
}

#[test]
fn the_spread_tells_the_middle_the_tail_and_the_worst() {
    let mut latency = Latency::new();
    for wait in 1..=101 {
        let mark = latency.committed_at(micros(1_000_000));
        latency.shown_at(mark, Some(micros(1_000_000 + wait)));
    }
    let summary = latency.summary();
    assert!(
        summary.contains("commit_to_vblank n 101 median_us 51 p99_us 100 max_us 101"),
        "{summary}"
    );
}

#[test]
fn the_clock_of_the_compositor_never_goes_back() {
    let mut latency = Latency::new();
    latency.input();
    let mark = latency.committed();
    assert!(mark.input.is_some_and(|input| input <= mark.commit));
    let summary = latency.summary();
    assert!(summary.contains("input_to_commit n 1 "), "{summary}");
    assert!(summary.contains("stale_input 0 "), "{summary}");
}
