//! The words on the right of the bar: the battery, the day and the time.

use std::time::Duration;

use jiff::ZonedDateTime;
use jiff::civil::Weekday;
use rust_i18n::t;

use crate::battery::Charge;

/// `Battery 87%    Fri 11   14:05`, without the battery on a machine that has none.
pub fn words(now: &ZonedDateTime, charge: Option<Charge>) -> String {
    let time = format!(
        "{} {}   {:02}:{:02}",
        day(now.weekday()),
        now.day(),
        now.hour(),
        now.minute()
    );
    match charge {
        Some(charge) => format!("{}    {time}", battery(charge)),
        None => time,
    }
}

/// How long until the words about the time change.
pub fn to_next_minute(now: &ZonedDateTime) -> Duration {
    let into = u64::try_from(now.second()).unwrap_or(0);
    // Just after, so a timer that fires a little early does not draw the old minute.
    Duration::from_secs(60_u64.saturating_sub(into).max(1)) + Duration::from_millis(50)
}

fn battery(charge: Charge) -> String {
    let percent = charge.percent;
    if charge.charging {
        t!("bar.charging", percent = percent).into_owned()
    } else {
        t!("bar.battery", percent = percent).into_owned()
    }
}

fn day(weekday: Weekday) -> String {
    let key = match weekday {
        Weekday::Monday => "bar.monday",
        Weekday::Tuesday => "bar.tuesday",
        Weekday::Wednesday => "bar.wednesday",
        Weekday::Thursday => "bar.thursday",
        Weekday::Friday => "bar.friday",
        Weekday::Saturday => "bar.saturday",
        Weekday::Sunday => "bar.sunday",
    };
    t!(key).into_owned()
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;

    // The language is global: these tests read English, the one nothing else changes.
    fn at(hour: i8, minute: i8, second: i8) -> ZonedDateTime {
        date(2026, 12, 11)
            .at(hour, minute, second, 0)
            .in_tz("UTC")
            .unwrap()
    }

    #[test]
    fn the_time_has_its_day_and_the_battery_when_there_is_one() {
        assert_eq!(words(&at(9, 5, 0), None), "Fri 11   09:05");
        let charge = Charge {
            percent: 87,
            charging: false,
        };
        assert_eq!(
            words(&at(14, 30, 0), Some(charge)),
            "Battery 87%    Fri 11   14:30"
        );
        let charge = Charge {
            percent: 5,
            charging: true,
        };
        assert!(words(&at(0, 0, 0), Some(charge)).starts_with("Charging 5%"));
    }

    #[test]
    fn every_day_has_a_name_of_its_own() {
        let mut names: Vec<_> = (7..14).map(|d| day(date(2026, 12, d).weekday())).collect();
        assert_eq!(names.first().map(String::as_str), Some("Mon"));
        names.sort();
        names.dedup();
        assert_eq!(names.len(), 7);
    }

    #[test]
    fn the_next_minute_is_waited_for_and_no_longer() {
        let after = Duration::from_millis(50);
        assert_eq!(
            to_next_minute(&at(1, 1, 0)),
            Duration::from_secs(60) + after
        );
        assert_eq!(
            to_next_minute(&at(1, 1, 59)),
            Duration::from_secs(1) + after
        );
    }
}
