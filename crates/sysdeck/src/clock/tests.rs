use super::*;

fn at(text: &str) -> ZonedDateTime {
    text.parse().unwrap()
}

#[test]
fn it_says_the_date_and_time_of_its_zone_to_the_minute() {
    let time = at("2026-12-09T14:05:59+01:00[Europe/Madrid]");

    assert_eq!(format(&time), "2026-12-09 14:05 CET");
}

#[test]
fn it_waits_for_the_next_minute() {
    assert_eq!(
        left_in_minute(&at("2026-12-09T14:05:00[UTC]")),
        Duration::from_secs(60)
    );
    assert_eq!(
        left_in_minute(&at("2026-12-09T14:05:59[UTC]")),
        Duration::from_secs(1)
    );
}
