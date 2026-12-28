//! Parsers for the `/proc` files the meters read. Pure functions over their text.

use std::time::Duration;

use super::{CpuTimes, LoadAverage, MemoryInfo};

/// One entry per core, from the `cpuN` lines of `/proc/stat`.
pub fn stat(text: &str) -> Result<Vec<CpuTimes>, String> {
    text.lines()
        .filter(|line| is_core_line(line))
        .map(core_times)
        .collect()
}

fn is_core_line(line: &str) -> bool {
    line.strip_prefix("cpu")
        .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
}

/// Fields are user, nice, system, idle, iowait, irq, softirq, steal. Guest time is
/// already inside user, so it is not added again.
fn core_times(line: &str) -> Result<CpuTimes, String> {
    let ticks = line
        .split_whitespace()
        .skip(1)
        .take(8)
        .map(|field| field.parse::<u64>().map_err(|e| format!("{line:?}: {e}")))
        .collect::<Result<Vec<_>, _>>()?;
    if ticks.len() < 5 {
        return Err(format!("{line:?}: too few fields"));
    }
    let total: u64 = ticks.iter().sum();
    let idle: u64 = ticks.iter().skip(3).take(2).sum();
    Ok(CpuTimes {
        busy: total.saturating_sub(idle),
        total,
    })
}

/// Memory and swap of `/proc/meminfo`, converted from KiB to bytes.
pub fn meminfo(text: &str) -> Result<MemoryInfo, String> {
    Ok(MemoryInfo {
        total: kib(text, "MemTotal")?,
        available: kib(text, "MemAvailable")?,
        swap_total: kib(text, "SwapTotal")?,
        swap_free: kib(text, "SwapFree")?,
    })
}

fn kib(text: &str, key: &str) -> Result<u64, String> {
    let value = text
        .lines()
        .find_map(|line| line.strip_prefix(key)?.strip_prefix(':'))
        .ok_or_else(|| format!("{key} is missing"))?;
    let kib: u64 = value
        .split_whitespace()
        .next()
        .and_then(|n| n.parse().ok())
        .ok_or_else(|| format!("{key} is not a number"))?;
    Ok(kib.saturating_mul(1024))
}

/// The first three fields of `/proc/loadavg`.
pub fn loadavg(text: &str) -> Result<LoadAverage, String> {
    let mut fields = text.split_whitespace().map(str::parse::<f64>);
    let mut next = || {
        fields
            .next()
            .ok_or_else(|| "loadavg has too few fields".to_owned())?
            .map_err(|e| format!("loadavg: {e}"))
    };
    Ok(LoadAverage {
        one: next()?,
        five: next()?,
        fifteen: next()?,
    })
}

/// Seconds since boot, the first field of `/proc/uptime`.
pub fn uptime(text: &str) -> Result<Duration, String> {
    let seconds: f64 = text
        .split_whitespace()
        .next()
        .and_then(|n| n.parse().ok())
        .ok_or("uptime is not a number")?;
    Duration::try_from_secs_f64(seconds).map_err(|e| format!("uptime: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const STAT: &str = "\
cpu  300 0 100 800 100 0 0 0 0 0
cpu0 100 10 50 400 50 5 5 10 7 0
cpu1 200 0 50 400 50 0 0 0 0 0
intr 1 2 3
ctxt 99
";

    #[test]
    fn stat_gives_one_entry_per_core_and_skips_the_aggregate() {
        let cores = stat(STAT).unwrap();
        // total = 100+10+50+400+50+5+5+10 (guest is not counted); idle = 400+50
        assert_eq!(
            cores,
            [
                CpuTimes {
                    busy: 180,
                    total: 630
                },
                CpuTimes {
                    busy: 250,
                    total: 700
                },
            ]
        );
    }

    #[test]
    fn stat_without_cores_is_empty() {
        assert_eq!(stat("cpu  1 2 3 4 5\nintr 1\n").unwrap(), []);
    }

    #[test]
    fn a_core_line_needs_at_least_the_idle_and_iowait_fields() {
        assert!(stat("cpu0 1 2 3\n").unwrap_err().contains("too few"));
    }

    #[test]
    fn a_core_line_with_text_instead_of_ticks_fails() {
        assert!(stat("cpu0 1 2 x 4 5\n").is_err());
    }

    #[test]
    fn an_older_kernel_with_fewer_fields_still_reads() {
        let cores = stat("cpu0 10 0 10 70 10\n").unwrap();
        assert_eq!(
            cores,
            [CpuTimes {
                busy: 20,
                total: 100
            }]
        );
    }

    const MEMINFO: &str = "\
MemTotal:       65483192 kB
MemFree:        13516212 kB
MemAvailable:   24758340 kB
SwapCached:            0 kB
SwapTotal:       8388604 kB
SwapFree:        8000000 kB
";

    #[test]
    fn meminfo_is_converted_to_bytes() {
        let memory = meminfo(MEMINFO).unwrap();
        assert_eq!(memory.total, 65_483_192 * 1024);
        assert_eq!(memory.available, 24_758_340 * 1024);
        assert_eq!(memory.swap_total, 8_388_604 * 1024);
        assert_eq!(memory.swap_free, 8_000_000 * 1024);
    }

    #[test]
    fn a_missing_key_is_named_in_the_error() {
        let err = meminfo("MemTotal: 1 kB\nMemFree: 1 kB\n").unwrap_err();
        assert_eq!(err, "MemAvailable is missing");
    }

    #[test]
    fn a_key_that_is_only_a_prefix_of_another_is_not_it() {
        assert!(kib("MemTotalX: 5 kB\n", "MemTotal").is_err());
    }

    #[test]
    fn a_non_numeric_value_fails() {
        let err = kib("MemTotal: lots kB\n", "MemTotal").unwrap_err();
        assert_eq!(err, "MemTotal is not a number");
    }

    #[test]
    fn used_memory_is_total_minus_available() {
        let memory = meminfo(MEMINFO).unwrap();
        assert_eq!(memory.used(), (65_483_192 - 24_758_340) * 1024);
        assert_eq!(memory.swap_used(), (8_388_604 - 8_000_000) * 1024);
    }

    #[test]
    fn loadavg_reads_the_three_averages() {
        let load = loadavg("0.70 2.45 3.72 6/3186 281904\n").unwrap();
        assert_eq!((load.one, load.five, load.fifteen), (0.70, 2.45, 3.72));
    }

    #[test]
    fn loadavg_with_missing_or_bad_fields_fails() {
        assert!(loadavg("0.70 2.45\n").unwrap_err().contains("too few"));
        assert!(loadavg("0.70 x 3.72\n").is_err());
    }

    #[test]
    fn uptime_reads_the_seconds_since_boot() {
        let up = uptime("269379.58 977497.17\n").unwrap();
        assert_eq!(up.as_secs(), 269_379);
    }

    #[test]
    fn a_bad_uptime_fails() {
        assert!(uptime("soon\n").is_err());
        assert!(uptime("-1.0 0\n").is_err());
        assert!(uptime("").is_err());
    }
}
