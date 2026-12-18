//! A date and time from seconds since the epoch, in UTC: the page needs no calendar library.

/// `2026-12-18 08:12 UTC`.
pub fn utc(epoch: i64) -> String {
    let days = epoch.div_euclid(86_400);
    let secs = epoch.rem_euclid(86_400);
    let (year, month, day) = civil(days);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02} UTC",
        secs / 3600,
        secs / 60 % 60
    )
}

/// The civil date of a day count since 1970-01-01 (the algorithm of Howard Hinnant).
fn civil(days: i64) -> (i64, i64, i64) {
    let shifted = days.saturating_add(719_468);
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_instants_are_written_in_utc() {
        for (epoch, want) in [
            (0, "1970-01-01 00:00 UTC"),
            (951_782_400, "2000-02-29 00:00 UTC"),
            (1_000_000_000, "2001-09-09 01:46 UTC"),
            (1_766_059_200, "2025-12-18 12:00 UTC"),
            (1_234_567_890, "2009-02-13 23:31 UTC"),
            (4_102_444_800, "2100-01-01 00:00 UTC"),
            (1_709_164_800, "2024-02-29 00:00 UTC"),
            (78_796_800, "1972-07-01 00:00 UTC"),
            (1_893_456_000, "2030-01-01 00:00 UTC"),
            (-86_400, "1969-12-31 00:00 UTC"),
            (86_399, "1970-01-01 23:59 UTC"),
            (4_107_542_400, "2100-03-01 00:00 UTC"),
            (4_133_980_740, "2100-12-31 23:59 UTC"),
            (7_240_876_200, "2199-06-15 10:30 UTC"),
            (13_574_563_200, "2400-02-29 00:00 UTC"),
            (13_574_649_600, "2400-03-01 00:00 UTC"),
            (-2_203_891_200, "1900-03-01 00:00 UTC"),
            (-11_670_998_400, "1600-02-29 00:00 UTC"),
        ] {
            assert_eq!(utc(epoch), want, "{epoch}");
        }
    }

    #[test]
    fn extreme_values_do_not_panic() {
        assert!(utc(i64::MAX).ends_with("UTC"));
        assert!(utc(i64::MIN).ends_with("UTC"));
    }
}
