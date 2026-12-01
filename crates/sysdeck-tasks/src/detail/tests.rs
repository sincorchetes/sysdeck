use sysdeck_core::host::process::RawProcess;

use super::*;

fn usage(pid: u32, start: u64, cpu: Option<f64>, rss: u64) -> ProcessUsage {
    ProcessUsage {
        io_rate: None,
        process: RawProcess {
            pid,
            start_ticks: start,
            resident_bytes: rss,
            ..RawProcess::default()
        },
        cpu_percent: cpu,
    }
}

#[test]
fn opening_records_the_first_figures() {
    let detail = Detail::open(&usage(7, 1, Some(12.0), 4096));
    assert_eq!(detail.cpu.values(), [12.0]);
    assert_eq!(detail.memory.values(), [4096.0]);
    assert_eq!(detail.latest.process.pid, 7);
    assert!(!detail.gone);
}

#[test]
fn a_process_without_a_cpu_figure_adds_no_cpu_reading() {
    let detail = Detail::open(&usage(7, 1, None, 10));
    assert!(detail.cpu.is_empty());
    assert_eq!(detail.memory.values(), [10.0]);
}

#[test]
fn each_list_adds_a_reading_and_updates_the_latest_figures() {
    let mut detail = Detail::open(&usage(7, 1, Some(1.0), 10));
    detail.observe(&[usage(3, 9, Some(50.0), 1), usage(7, 1, Some(2.0), 20)]);
    assert_eq!(detail.cpu.values(), [1.0, 2.0]);
    assert_eq!(detail.memory.values(), [10.0, 20.0]);
    assert_eq!(detail.latest.cpu_percent, Some(2.0));
    assert!(!detail.gone);
}

#[test]
fn a_process_missing_from_the_list_is_gone_and_keeps_its_last_figures() {
    let mut detail = Detail::open(&usage(7, 1, Some(1.0), 10));
    detail.observe(&[usage(3, 9, Some(50.0), 1)]);
    assert!(detail.gone);
    assert_eq!(detail.latest.process.pid, 7);
    assert_eq!(detail.cpu.values(), [1.0]);
}

#[test]
fn a_reused_pid_is_not_the_same_process() {
    let mut detail = Detail::open(&usage(7, 1, Some(1.0), 10));
    detail.observe(&[usage(7, 2, Some(99.0), 99)]);
    assert!(detail.gone);
    assert_eq!(detail.cpu.values(), [1.0]);
}

#[test]
fn the_same_start_time_under_another_pid_is_not_the_same_process() {
    let mut detail = Detail::open(&usage(7, 1, Some(1.0), 10));
    detail.observe(&[usage(8, 1, Some(99.0), 99)]);
    assert!(detail.gone);
}
