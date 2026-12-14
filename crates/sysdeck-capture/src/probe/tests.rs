use super::*;

fn millis(numbers: &[u64]) -> Vec<Duration> {
    numbers.iter().map(|n| Duration::from_millis(*n)).collect()
}

#[test]
fn the_spread_says_the_median_the_slow_end_and_the_worst() {
    let samples = millis(&(1..=100).collect::<Vec<_>>());
    assert_eq!(spread(&samples), "median 51000 p99 100000 max 100000");
    assert_eq!(spread(&millis(&[7])), "median 7000 p99 7000 max 7000");
    assert_eq!(spread(&[]), "median 0 p99 0 max 0");
}

#[test]
fn the_spread_does_not_depend_on_the_order() {
    assert_eq!(spread(&millis(&[9, 1, 5])), spread(&millis(&[1, 5, 9])));
}

#[test]
fn a_probe_that_is_off_does_the_work_and_keeps_nothing() {
    let mut probe = Probe::with("read", false);
    assert_eq!(probe.time(10, || 42), 42);
    assert!(probe.took.is_empty());
    assert_eq!(probe.bytes, 0);
}

#[test]
fn a_probe_that_is_on_counts_each_picture_and_its_bytes() {
    let mut probe = Probe::with("read", true);
    assert_eq!(probe.time(1_000_000, || "a"), "a");
    assert_eq!(probe.time(3_000_000, || "b"), "b");
    assert_eq!(probe.took.len(), 2);
    assert_eq!(probe.bytes, 4_000_000);
    let line = probe.summary();
    assert!(line.starts_with("read: 2 pictures,"), "{line}");
    assert!(line.contains("2.0 MB each"), "{line}");
}

#[test]
fn the_count_starts_again_after_it_is_said() {
    let mut probe = Probe::with("copy", true);
    for _ in 0..REPORT_EVERY {
        probe.time(8, || ());
    }
    assert!(probe.took.is_empty());
    assert_eq!(probe.bytes, 0);
    probe.time(8, || ());
    assert_eq!(probe.took.len(), 1);
}
