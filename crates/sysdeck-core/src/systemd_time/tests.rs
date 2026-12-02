use super::*;

#[test]
fn spans_are_numbers_with_the_units_systemd_knows() {
    for (text, seconds) in [
        ("15min", 900.0),
        ("1h 30min", 5400.0),
        ("2.5d", 216_000.0),
        ("90", 90.0),
        ("1w", 604_800.0),
        ("500ms", 0.5),
        ("1h30m", 5400.0),
        ("3 hours", 10_800.0),
    ] {
        assert_eq!(timespan_seconds(text), Some(seconds), "{text}");
    }
    for bad in [
        "",
        "soon",
        "min",
        "-5min",
        "1x",
        "5 parsecs",
        "0",
        "1h\n",
        "1..5h",
        &"1h ".repeat(30),
    ] {
        assert_eq!(timespan_seconds(bad), None, "{bad:?}");
    }
}

#[test]
fn calendar_events_are_the_shortcuts_and_the_weekday_date_time_forms() {
    for good in [
        "daily",
        "Weekly",
        "minutely",
        "*-*-* 03:00:00",
        "Mon..Fri *-*-* 08:30",
        "Mon,Wed 12:00",
        "Sat",
        "*-*-01 00:00",
        "2026-12-25 09:00",
        "*-12-24 18:00:00",
        "*-*~1 00:00",
        "*:0/15",
        "*-*-* *:00:00",
        "hourly UTC",
        "Mon *-*-* 08:00 Europe/Madrid",
        "*-*-* 10:00:30.5",
        "Monday..Friday 07:00",
    ] {
        assert!(is_calendar(good), "{good}");
    }
    for bad in [
        "",
        "blabla",
        "25:00",
        "*-13-01 00:00",
        "*-*-32 00:00",
        "Fun 10:00",
        "10:00:00:00",
        "daily daily",
        "*/0:00",
        "*-*-* 24:00",
        "$(reboot)",
        "daily\nUnit=x",
        &"d".repeat(101),
    ] {
        assert!(!is_calendar(bad), "{bad:?}");
    }
}
