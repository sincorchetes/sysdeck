//! Integration test: `ProcHost` against a directory laid out like `/proc`, and
//! against the real one.

use std::{fs, path::PathBuf};

use sysdeck_core::host::{HostSource, ProcHost};

fn fixture(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    for (file, text) in files {
        let path = dir.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    dir
}

const FILES: [(&str, &str); 4] = [
    ("stat", "cpu  3 0 1 8 1\ncpu0 3 0 1 8 1\n"),
    (
        "meminfo",
        "MemTotal: 100 kB\nMemAvailable: 40 kB\nSwapTotal: 10 kB\nSwapFree: 10 kB\n",
    ),
    ("loadavg", "1.50 1.00 0.50 1/100 42\n"),
    ("uptime", "90.5 10.0\n"),
];

#[test]
fn it_reads_every_file_into_one_snapshot() {
    let dir = fixture("host_proc_ok", &FILES);
    let snapshot = ProcHost::at(dir).snapshot().unwrap();
    assert_eq!(snapshot.cores.len(), 1);
    assert_eq!(snapshot.cores[0].total, 13);
    assert_eq!(snapshot.memory.used(), 60 * 1024);
    assert_eq!(snapshot.load.one, 1.5);
    assert_eq!(snapshot.uptime.as_secs(), 90);
}

#[test]
fn a_missing_file_is_reported_with_its_path() {
    let dir = fixture("host_proc_missing", &FILES[..3]);
    let err = ProcHost::at(dir).snapshot().unwrap_err();
    assert!(err.contains("uptime"), "{err}");
}

#[test]
fn a_malformed_file_is_reported() {
    let mut files = FILES;
    files[2] = ("loadavg", "nonsense\n");
    let dir = fixture("host_proc_bad", &files);
    assert!(ProcHost::at(dir).snapshot().is_err());
}

#[test]
fn the_real_proc_reads_on_this_machine() {
    let snapshot = ProcHost::new().snapshot().unwrap();
    assert!(!snapshot.cores.is_empty());
    assert!(snapshot.memory.total > 0);
    assert!(snapshot.uptime.as_secs() > 0);
}

const PSI: &str = "some avg10=1.50 avg60=1.00 avg300=0.50 total=10\nfull avg10=0.25 avg60=0.20 avg300=0.10 total=5\n";

#[test]
fn the_pressure_of_each_resource_is_read_from_its_file() {
    let mut files = FILES.to_vec();
    files.extend([
        (
            "pressure/cpu",
            "some avg10=3.00 avg60=2.00 avg300=1.00 total=1\n",
        ),
        ("pressure/memory", PSI),
        ("pressure/io", PSI),
    ]);
    let dir = fixture("host_proc_psi", &files);

    let pressure = ProcHost::at(dir).snapshot().unwrap().pressure;

    let cpu = pressure.cpu.unwrap();
    assert_eq!(cpu.some.ten_seconds, 3.0);
    assert_eq!(
        cpu.full, None,
        "an older kernel does not say full for the CPU"
    );
    let io = pressure.io.unwrap();
    assert_eq!(io.some.minute, 1.0);
    assert_eq!(io.full.unwrap().ten_seconds, 0.25);
    assert!(pressure.memory.is_some());
}

#[test]
fn a_kernel_without_pressure_files_has_no_pressure_and_it_is_not_an_error() {
    let dir = fixture("host_proc_nopsi", &FILES);

    let snapshot = ProcHost::at(dir).snapshot().unwrap();

    assert_eq!(snapshot.pressure, Default::default());
    assert!(snapshot.pressure.cpu.is_none());
}

#[test]
fn a_pressure_file_that_cannot_be_understood_is_reported_with_its_path() {
    let mut files = FILES.to_vec();
    files.push(("pressure/io", "nonsense\n"));
    let dir = fixture("host_proc_badpsi", &files);

    let err = ProcHost::at(dir).snapshot().unwrap_err();

    assert!(err.contains("pressure") && err.contains("io"), "{err}");
}

#[test]
fn a_resource_whose_file_is_missing_among_the_others_has_none() {
    let mut files = FILES.to_vec();
    files.push(("pressure/memory", PSI));
    let dir = fixture("host_proc_somepsi", &files);

    let pressure = ProcHost::at(dir).snapshot().unwrap().pressure;

    assert!(pressure.memory.is_some());
    assert!(pressure.cpu.is_none() && pressure.io.is_none());
}

const NET_DEV: &str = "\
Inter-|   Receive                                                |  Transmit
 face |bytes    packets errs drop fifo frame compressed multicast|bytes    packets errs drop fifo colls carrier compressed
    lo:   39918     231    0    0    0     0          0         0    39918     231    0    0    0     0       0          0
wlp2s0: 5580308292 3923052    0 10307    0     0          0         0 116349665  260798    0    0    0     0       0          0
";

#[test]
fn the_traffic_of_each_interface_is_read_from_net_dev() {
    let mut files = FILES.to_vec();
    files.push(("net/dev", NET_DEV));
    let dir = fixture("host_proc_net", &files);

    let net = ProcHost::at(dir).snapshot().unwrap().net;

    let names: Vec<&str> = net.iter().map(|i| i.name.as_str()).collect();
    assert_eq!(names, ["lo", "wlp2s0"]);
    assert_eq!(
        (net[1].rx_bytes, net[1].tx_bytes),
        (5_580_308_292, 116_349_665)
    );
}

#[test]
fn a_kernel_without_net_dev_has_no_interfaces_and_it_is_not_an_error() {
    let dir = fixture("host_proc_nonet", &FILES);

    let snapshot = ProcHost::at(dir).snapshot().unwrap();

    assert!(snapshot.net.is_empty());
}

#[test]
fn a_net_dev_that_cannot_be_understood_is_reported_with_its_path() {
    let mut files = FILES.to_vec();
    files.push(("net/dev", "h1\nh2\neth0: 1 2 3\n"));
    let dir = fixture("host_proc_badnet", &files);

    let err = ProcHost::at(dir).snapshot().unwrap_err();

    assert!(err.contains("net") && err.contains("eth0"), "{err}");
}
