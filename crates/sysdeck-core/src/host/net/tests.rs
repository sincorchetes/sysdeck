use std::time::Duration;

use super::*;

const DEV: &str = "\
Inter-|   Receive                                                |  Transmit
 face |bytes    packets errs drop fifo frame compressed multicast|bytes    packets errs drop fifo colls carrier compressed
    lo:   39918     231    0    0    0     0          0         0    39918     231    0    0    0     0       0          0
wlp2s0: 5580308292 3923052    0 10307    0     0          0         0 116349665  260798    0    0    0     0       0          0
tailscale0:    1000       5    0    0    0     0          0         0     2000       6    0    0    0     0       0          0
";

fn counters(name: &str, rx: u64, tx: u64) -> InterfaceCounters {
    InterfaceCounters {
        name: name.into(),
        rx_bytes: rx,
        tx_bytes: tx,
    }
}

#[test]
fn each_line_gives_the_bytes_received_and_sent() {
    let got = parse(DEV).unwrap();

    assert_eq!(
        got,
        [
            counters("lo", 39918, 39918),
            counters("wlp2s0", 5_580_308_292, 116_349_665),
            counters("tailscale0", 1000, 2000),
        ]
    );
}

#[test]
fn a_name_with_no_space_before_the_numbers_is_read_too() {
    // A long name leaves no gap after the colon.
    let text = "h1\nh2\nveth1234567890:123 1 0 0 0 0 0 0 456 1 0 0 0 0 0 0\n";

    assert_eq!(parse(text).unwrap(), [counters("veth1234567890", 123, 456)]);
}

#[test]
fn there_may_be_no_interface_at_all() {
    assert_eq!(parse("h1\nh2\n").unwrap(), []);
    assert_eq!(parse("").unwrap(), []);
}

#[test]
fn a_line_that_is_not_an_interface_is_refused() {
    assert!(
        parse("h1\nh2\nno colon here\n")
            .unwrap_err()
            .contains("without an interface")
    );
}

#[test]
fn a_line_with_too_few_numbers_names_the_interface() {
    let err = parse("h1\nh2\neth0: 1 2 3\n").unwrap_err();

    assert!(err.contains("eth0") && err.contains("too few"), "{err}");
}

#[test]
fn a_number_that_is_not_one_names_the_interface_and_the_field() {
    let err = parse("h1\nh2\neth0: lots 1 0 0 0 0 0 0 4 1 0 0 0 0 0 0\n").unwrap_err();

    assert!(err.contains("eth0") && err.contains("field 0"), "{err}");
}

#[test]
fn the_first_reading_has_totals_and_no_rates() {
    let usage = NetSampler::default().usage(vec![counters("eth0", 100, 200)], Instant::now());

    assert_eq!(usage[0].rx_bytes, 100);
    assert_eq!((usage[0].rx_rate, usage[0].tx_rate), (None, None));
    assert_eq!(usage[0].rate(), None);
}

#[test]
fn bytes_over_seconds_is_the_rate_in_each_direction() {
    let t0 = Instant::now();
    let mut sampler = NetSampler::default();
    sampler.usage(vec![counters("eth0", 1000, 0)], t0);

    let usage = sampler.usage(
        vec![counters("eth0", 5000, 500)],
        t0 + Duration::from_secs(2),
    );

    assert_eq!(usage[0].rx_rate, Some(2000.0));
    assert_eq!(usage[0].tx_rate, Some(250.0));
    assert_eq!(usage[0].rate(), Some(2250.0));
}

#[test]
fn an_interface_that_appeared_since_the_last_reading_has_no_rate_yet() {
    let t0 = Instant::now();
    let mut sampler = NetSampler::default();
    sampler.usage(vec![counters("eth0", 0, 0)], t0);

    let usage = sampler.usage(
        vec![counters("eth0", 10, 10), counters("wg0", 999, 999)],
        t0 + Duration::from_secs(1),
    );

    assert_eq!(usage[0].rx_rate, Some(10.0));
    assert_eq!(usage[1].rx_rate, None);
    assert_eq!(usage[1].rx_bytes, 999, "its totals are known");
}

#[test]
fn a_counter_that_went_down_is_an_interface_that_came_back_and_moved_nothing() {
    let t0 = Instant::now();
    let mut sampler = NetSampler::default();
    sampler.usage(vec![counters("eth0", 9000, 9000)], t0);

    let usage = sampler.usage(vec![counters("eth0", 10, 10)], t0 + Duration::from_secs(1));

    assert_eq!(usage[0].rate(), Some(0.0));
}

#[test]
fn readings_at_the_same_instant_give_no_rates() {
    let t0 = Instant::now();
    let mut sampler = NetSampler::default();
    sampler.usage(vec![counters("eth0", 0, 0)], t0);

    let usage = sampler.usage(vec![counters("eth0", 100, 100)], t0);

    assert_eq!(usage[0].rate(), None);
}

#[test]
fn an_interface_that_is_there_and_never_used_is_told() {
    assert!(
        InterfaceUsage {
            name: "docker0".into(),
            ..Default::default()
        }
        .is_unused()
    );
    assert!(
        !InterfaceUsage {
            tx_bytes: 1,
            ..Default::default()
        }
        .is_unused()
    );
}

#[test]
fn only_the_direction_that_is_known_counts_in_the_total_rate() {
    let usage = InterfaceUsage {
        rx_rate: Some(5.0),
        tx_rate: None,
        ..Default::default()
    };

    assert_eq!(usage.rate(), Some(5.0));
}
