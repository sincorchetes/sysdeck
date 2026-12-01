//! Text formatting the panels share.

use std::time::Duration;

/// `512 B`, `1.5 KiB`, `16.9 GiB`.
pub fn human_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

/// `0 B/s`, `1.5 KiB/s`, `16.9 MiB/s`: bytes a second as [`human_bytes`] says bytes. What
/// is not a number, or is below zero, is nothing moving.
pub fn human_rate(bytes_per_second: f64) -> String {
    let bytes = if bytes_per_second.is_finite() && bytes_per_second > 0.0 {
        bytes_per_second.round() as u64
    } else {
        0
    };
    format!("{}/s", human_bytes(bytes))
}

/// `02:49:39`, or `3d 02:49:39` from one day on.
pub fn human_duration(duration: Duration) -> String {
    let secs = duration.as_secs();
    let (days, hours, minutes, seconds) =
        (secs / 86_400, secs / 3600 % 24, secs / 60 % 60, secs % 60);
    let clock = format!("{hours:02}:{minutes:02}:{seconds:02}");
    if days == 0 {
        clock
    } else {
        format!("{days}d {clock}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations_show_days_only_when_there_are_some() {
        for (secs, want) in [
            (0, "00:00:00"),
            (59, "00:00:59"),
            (3661, "01:01:01"),
            (86_399, "23:59:59"),
            (86_400, "1d 00:00:00"),
            (269_379, "3d 02:49:39"),
        ] {
            assert_eq!(human_duration(Duration::from_secs(secs)), want, "{secs}");
        }
    }

    #[test]
    fn bytes_are_shown_in_binary_units() {
        for (bytes, want) in [
            (0, "0 B"),
            (1023, "1023 B"),
            (1024, "1.0 KiB"),
            (1536, "1.5 KiB"),
            (5 * 1024 * 1024, "5.0 MiB"),
            (18_144_551_866, "16.9 GiB"),
            (3 * 1024_u64.pow(4), "3.0 TiB"),
            (u64::MAX, "16777216.0 TiB"),
        ] {
            assert_eq!(human_bytes(bytes), want, "{bytes}");
        }
    }

    #[test]
    fn a_rate_is_bytes_a_second_in_binary_units() {
        for (rate, want) in [
            (0.0, "0 B/s"),
            (0.4, "0 B/s"),
            (512.0, "512 B/s"),
            (1536.0, "1.5 KiB/s"),
            (5.0 * 1024.0 * 1024.0, "5.0 MiB/s"),
            (3.0 * 1024.0_f64.powi(3), "3.0 GiB/s"),
        ] {
            assert_eq!(human_rate(rate), want, "{rate}");
        }
    }

    #[test]
    fn what_is_not_a_rate_is_nothing_moving() {
        for rate in [-5.0, f64::NAN, f64::NEG_INFINITY, f64::INFINITY] {
            assert_eq!(human_rate(rate), "0 B/s", "{rate}");
        }
    }
}
