//! A measurement, not a test: how long a pass over a real home takes, how big its index is, how much
//! memory the pass held at its peak, and how long a search takes over it. It does nothing unless it is
//! asked for, with a home to look at, and it never writes outside the folder it is given:
//!
//! ```text
//! SYSDECK_FINDER_MEASURE_HOME=$HOME cargo test --release -p sysdeck-finder-scan --test measure \
//!     -- --ignored --nocapture
//! ```
//!
//! `docs/design/finder.md` has what it measured and on which machine.

#![allow(clippy::unwrap_used)]

use std::env;
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use sysdeck_finder_index::{FILE_NAME, Query, RealFilesystem, load, scan, search, write_atomic};
use sysdeck_testutil::TempDir;

/// The most memory that this process has held, in KiB, as the kernel counts it.
fn peak_kib() -> u64 {
    fs::read_to_string("/proc/self/status")
        .unwrap_or_default()
        .lines()
        .find_map(|line| line.strip_prefix("VmHWM:"))
        .and_then(|rest| rest.split_whitespace().next())
        .and_then(|number| number.parse().ok())
        .unwrap_or(0)
}

fn median(mut times: Vec<Duration>) -> Duration {
    times.sort();
    times[times.len() / 2]
}

#[test]
#[ignore = "a measurement over a real home: asked for with SYSDECK_FINDER_MEASURE_HOME"]
fn how_a_real_home_costs() {
    let Some(home) = env::var_os("SYSDECK_FINDER_MEASURE_HOME").map(PathBuf::from) else {
        return;
    };
    let home = fs::canonicalize(home).unwrap();
    let dir = TempDir::new("finder-measure");

    let started = Instant::now();
    let index = scan(&RealFilesystem, &home, 1).unwrap();
    let walked = started.elapsed();
    let after_walk = peak_kib();

    let started = Instant::now();
    write_atomic(dir.path(), &index).unwrap();
    let written = started.elapsed();
    let after_write = peak_kib();
    let bytes = fs::metadata(dir.path().join(FILE_NAME)).unwrap().len();

    let started = Instant::now();
    let loaded = load(&dir.path().join(FILE_NAME)).unwrap();
    let read = started.elapsed();
    assert_eq!(loaded.entries.len(), index.entries.len());

    println!("entries            {}", index.entries.len());
    println!("skipped            {}", index.skipped);
    println!("partial            {}", index.partial);
    println!("walk               {walked:.2?}");
    println!("write              {written:.2?}");
    println!("read               {read:.2?}");
    println!("index on disk      {:.1} MiB", bytes as f64 / 1_048_576.0);
    println!("peak after walk    {:.0} MiB", after_walk as f64 / 1024.0);
    println!(
        "peak after write   {:.0} MiB (what a pass holds at most)",
        after_write as f64 / 1024.0
    );
    for question in ["a", "report", "report pdf", "config", "node", "zzzzqqq"] {
        let query = Query::parse(question).unwrap();
        let times: Vec<_> = (0..15)
            .map(|_| {
                let started = Instant::now();
                let hits = search(&loaded, &query);
                let took = started.elapsed();
                std::hint::black_box(hits.len());
                took
            })
            .collect();
        let hits = search(&loaded, &query).len();
        println!(
            "search {question:<12} {:>9.2?} median, {hits} results",
            median(times)
        );
    }
}
