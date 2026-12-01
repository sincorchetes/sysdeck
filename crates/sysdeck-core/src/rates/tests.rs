use std::time::Duration;

use super::*;

fn unit(
    cgroup: &str,
    read: Option<u64>,
    write: Option<u64>,
    net_in: Option<u64>,
    net_out: Option<u64>,
) -> UnitUsage {
    UnitUsage {
        name: "a.service".into(),
        cgroup: cgroup.into(),
        io_read_bytes: read,
        io_write_bytes: write,
        ip_in_bytes: net_in,
        ip_out_bytes: net_out,
        ..UnitUsage::default()
    }
}

fn counted(read: u64, write: u64, net_in: u64, net_out: u64) -> UnitUsage {
    unit("/a", Some(read), Some(write), Some(net_in), Some(net_out))
}

#[test]
fn the_first_reading_has_no_rates() {
    let mut units = [counted(100, 200, 300, 400)];

    RateSampler::default().fill(&mut units, Instant::now());

    assert_eq!(units[0].rates, Rates::default());
}

#[test]
fn bytes_over_seconds_is_the_rate() {
    let t0 = Instant::now();
    let mut sampler = RateSampler::default();
    sampler.fill(&mut [counted(1000, 0, 0, 5000)], t0);

    let mut units = [counted(3000, 500, 4000, 5000)];
    sampler.fill(&mut units, t0 + Duration::from_secs(2));

    assert_eq!(
        units[0].rates,
        Rates {
            io_read: Some(1000.0),
            io_write: Some(250.0),
            net_in: Some(2000.0),
            net_out: Some(0.0),
        }
    );
}

#[test]
fn a_unit_new_since_the_last_reading_has_no_rates() {
    let t0 = Instant::now();
    let mut sampler = RateSampler::default();
    sampler.fill(&mut [unit("/a", Some(1), None, None, None)], t0);

    let mut units = [unit("/b", Some(999), None, None, None)];
    sampler.fill(&mut units, t0 + Duration::from_secs(1));

    assert_eq!(units[0].rates, Rates::default());
}

#[test]
fn a_counter_that_went_down_is_a_unit_that_started_again_and_moved_nothing() {
    let t0 = Instant::now();
    let mut sampler = RateSampler::default();
    sampler.fill(&mut [counted(9000, 9000, 9000, 9000)], t0);

    let mut units = [counted(10, 10, 10, 10)];
    sampler.fill(&mut units, t0 + Duration::from_secs(1));

    assert_eq!(units[0].rates.io(), Some(0.0));
    assert_eq!(units[0].rates.net(), Some(0.0));
}

#[test]
fn what_systemd_does_not_account_for_has_no_rate() {
    let t0 = Instant::now();
    let mut sampler = RateSampler::default();
    sampler.fill(&mut [unit("/a", Some(0), Some(0), None, None)], t0);

    let mut units = [unit("/a", Some(100), Some(100), None, None)];
    sampler.fill(&mut units, t0 + Duration::from_secs(1));

    assert_eq!(units[0].rates.io(), Some(200.0));
    assert_eq!(units[0].rates.net_in, None);
    assert_eq!(units[0].rates.net_out, None);
    assert_eq!(units[0].rates.net(), None, "no network figure at all");
}

#[test]
fn a_counter_that_appears_later_has_no_rate_until_there_are_two_readings_of_it() {
    let t0 = Instant::now();
    let mut sampler = RateSampler::default();
    sampler.fill(&mut [unit("/a", Some(0), None, None, None)], t0);

    let mut units = [unit("/a", Some(0), None, Some(500), None)];
    sampler.fill(&mut units, t0 + Duration::from_secs(1));

    assert_eq!(units[0].rates.net_in, None);
}

#[test]
fn readings_at_the_same_instant_give_no_rates() {
    let t0 = Instant::now();
    let mut sampler = RateSampler::default();
    sampler.fill(&mut [counted(0, 0, 0, 0)], t0);

    let mut units = [counted(100, 100, 100, 100)];
    sampler.fill(&mut units, t0);

    assert_eq!(units[0].rates, Rates::default());
}

#[test]
fn units_with_the_same_name_in_different_cgroups_are_told_apart() {
    let t0 = Instant::now();
    let mut sampler = RateSampler::default();
    let in_cgroup = |cgroup: &str, read| UnitUsage {
        name: "dbus.service".into(),
        ..unit(cgroup, Some(read), None, None, None)
    };
    sampler.fill(
        &mut [
            in_cgroup("/system.slice/dbus.service", 0),
            in_cgroup("/user.slice/dbus.service", 5000),
        ],
        t0,
    );

    let mut units = [
        in_cgroup("/system.slice/dbus.service", 100),
        in_cgroup("/user.slice/dbus.service", 5050),
    ];
    sampler.fill(&mut units, t0 + Duration::from_secs(1));

    assert_eq!(units[0].rates.io_read, Some(100.0));
    assert_eq!(units[1].rates.io_read, Some(50.0));
}

#[test]
fn disk_and_network_add_their_two_directions() {
    let rates = Rates {
        io_read: Some(10.0),
        io_write: Some(5.0),
        net_in: Some(1.0),
        net_out: None,
    };

    assert_eq!(rates.io(), Some(15.0));
    assert_eq!(
        rates.net(),
        Some(1.0),
        "the direction that is known counts alone"
    );
    assert_eq!(Rates::default().io(), None);
}

#[test]
fn a_unit_is_idle_below_a_kibibyte_a_second_of_disk_and_network() {
    let at = |io: f64, net: f64| Rates {
        io_read: Some(io),
        io_write: Some(0.0),
        net_in: Some(net),
        net_out: Some(0.0),
    };

    assert!(at(0.0, 0.0).is_idle());
    assert!(at(1023.0, 1023.0).is_idle());
    assert!(!at(1024.0, 0.0).is_idle());
    assert!(!at(0.0, 1024.0).is_idle());
}

#[test]
fn a_unit_with_no_figures_is_idle_since_nothing_is_known_to_move() {
    assert!(Rates::default().is_idle());
}
