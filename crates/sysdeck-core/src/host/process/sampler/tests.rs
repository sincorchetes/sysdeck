use std::time::Duration;

use super::*;
use crate::host::process::RawProcess;

fn proc(pid: u32, start: u64, ticks: u64) -> RawProcess {
    RawProcess {
        pid,
        start_ticks: start,
        cpu_ticks: ticks,
        ..RawProcess::default()
    }
}

fn snap(machine: u64, cores: usize, procs: Vec<RawProcess>) -> ProcessSnapshot {
    ProcessSnapshot {
        processes: procs,
        machine_ticks: machine,
        cores,
    }
}

#[test]
fn the_first_reading_has_no_percentages() {
    let usage = ProcessSampler::default().usage(snap(400, 4, vec![proc(1, 0, 50)]));
    assert_eq!(usage[0].cpu_percent, None);
}

#[test]
fn one_busy_core_is_one_hundred_percent() {
    let mut sampler = ProcessSampler::default();
    sampler.usage(snap(400, 4, vec![proc(1, 0, 10), proc(2, 0, 0)]));
    // 4 cores x 100 ticks elapsed: 100 ticks per core.
    let usage = sampler.usage(snap(800, 4, vec![proc(1, 0, 110), proc(2, 0, 25)]));
    assert_eq!(usage[0].cpu_percent, Some(100.0));
    assert_eq!(usage[1].cpu_percent, Some(25.0));
}

#[test]
fn a_new_process_or_a_reused_pid_starts_without_a_percentage() {
    let mut sampler = ProcessSampler::default();
    sampler.usage(snap(100, 1, vec![proc(1, 5, 10)]));
    let usage = sampler.usage(snap(200, 1, vec![proc(1, 9, 90), proc(2, 9, 90)]));
    assert_eq!(usage[0].cpu_percent, None);
    assert_eq!(usage[1].cpu_percent, None);
}

#[test]
fn no_elapsed_machine_time_gives_no_percentage() {
    let mut sampler = ProcessSampler::default();
    sampler.usage(snap(100, 1, vec![proc(1, 0, 10)]));
    assert_eq!(
        sampler.usage(snap(100, 1, vec![proc(1, 0, 20)]))[0].cpu_percent,
        None
    );
}

#[test]
fn a_counter_that_went_backwards_reads_zero() {
    let mut sampler = ProcessSampler::default();
    sampler.usage(snap(100, 1, vec![proc(1, 0, 50)]));
    let usage = sampler.usage(snap(200, 1, vec![proc(1, 0, 10)]));
    assert_eq!(usage[0].cpu_percent, Some(0.0));
}

fn with_io(pid: u32, read: u64, write: u64) -> RawProcess {
    RawProcess {
        pid,
        io: Some(IoCounters {
            read_bytes: read,
            write_bytes: write,
        }),
        ..RawProcess::default()
    }
}

#[test]
fn the_first_reading_has_no_io_rate() {
    let usage = ProcessSampler::default().usage(snap(100, 1, vec![with_io(1, 10, 10)]));

    assert_eq!(usage[0].io_rate, None);
}

#[test]
fn bytes_over_seconds_is_the_io_rate() {
    let t0 = Instant::now();
    let mut sampler = ProcessSampler::default();
    sampler.usage_at(snap(100, 1, vec![with_io(1, 1000, 0)]), t0);

    let usage = sampler.usage_at(
        snap(200, 1, vec![with_io(1, 5000, 600)]),
        t0 + Duration::from_secs(2),
    );

    assert_eq!(
        usage[0].io_rate,
        Some(IoRate {
            read: 2000.0,
            write: 300.0
        })
    );
    assert_eq!(usage[0].io_rate.unwrap().total(), 2300.0);
}

#[test]
fn a_process_whose_io_cannot_be_read_has_no_rate() {
    let t0 = Instant::now();
    let mut sampler = ProcessSampler::default();
    sampler.usage_at(snap(100, 1, vec![proc(1, 0, 0)]), t0);

    let usage = sampler.usage_at(
        snap(200, 1, vec![proc(1, 0, 0)]),
        t0 + Duration::from_secs(1),
    );

    assert_eq!(usage[0].io_rate, None);
}

#[test]
fn a_reused_pid_or_a_counter_that_went_down_does_not_inherit_the_io() {
    let t0 = Instant::now();
    let mut sampler = ProcessSampler::default();
    sampler.usage_at(snap(100, 1, vec![with_io(1, 9000, 9000)]), t0);
    let later = t0 + Duration::from_secs(1);

    let reused = RawProcess {
        start_ticks: 7,
        ..with_io(1, 5, 5)
    };
    assert_eq!(
        sampler.usage_at(snap(200, 1, vec![reused]), later)[0].io_rate,
        None
    );

    let mut sampler = ProcessSampler::default();
    sampler.usage_at(snap(100, 1, vec![with_io(1, 9000, 9000)]), t0);
    let down = sampler.usage_at(snap(200, 1, vec![with_io(1, 5, 5)]), later);
    assert_eq!(down[0].io_rate.unwrap().total(), 0.0);
}

#[test]
fn readings_at_the_same_instant_give_no_io_rate() {
    let t0 = Instant::now();
    let mut sampler = ProcessSampler::default();
    sampler.usage_at(snap(100, 1, vec![with_io(1, 0, 0)]), t0);

    let usage = sampler.usage_at(snap(200, 1, vec![with_io(1, 100, 100)]), t0);

    assert_eq!(usage[0].io_rate, None);
}
